//! Ejecución de las acciones de un hallazgo.

use crate::context::{CancelToken, ScanContext};
use crate::env::Env;
use crate::error::{Error, Result};
use crate::fsutil::{self, DeleteStats};
use crate::model::{Action, CleanOutcome, Finding};
use crate::module::CleanerModule;
use crate::safety;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::Duration;

/// Limpia un hallazgo. Con `dry_run` sólo informa lo que se liberaría.
///
/// Las exclusiones se comprueban **aquí otra vez**, con las que hay ahora: el
/// usuario pudo añadir una después de analizar, y un módulo pudo no mirarlas.
pub fn execute(
    finding: &Finding,
    module: &dyn CleanerModule,
    ctx: &ScanContext,
    dry_run: bool,
) -> CleanOutcome {
    let mut out = CleanOutcome {
        finding_id: finding.id.clone(),
        ..Default::default()
    };

    if finding.requires_admin && !ctx.is_admin {
        out.skipped_items = finding.items;
        out.errors.push(Error::RequiresAdmin.to_string());
        return out;
    }
    if dry_run {
        out.freed_bytes = finding.bytes;
        out.removed_items = finding.items;
        return out;
    }

    // Comandos y limpiezas propias actúan sobre la ruta del hallazgo.
    if let (Action::RunCommand { .. } | Action::Custom { .. }, Some(path)) =
        (&finding.action, &finding.path)
    {
        if let Err(e) = check_exclusions(path, ctx) {
            out.errors.push(e.to_string());
            return out;
        }
    }

    let mut stats = DeleteStats::default();
    match &finding.action {
        Action::DeleteContents { roots, filter } => {
            for root in roots {
                if ctx.cancel.is_cancelled() {
                    break;
                }
                let allowed = safety::check_target(root, &ctx.env).and_then(|()| {
                    if ctx.is_excluded(root) {
                        return Err(Error::Excluded(root.clone()));
                    }
                    Ok(())
                });
                if let Err(e) = allowed {
                    out.errors.push(e.to_string());
                    continue;
                }
                let mut filter = filter.clone();
                filter.exclude.extend(ctx.exclusions_in(root).cloned());
                let s = fsutil::delete_contents(root, &filter, &ctx.cancel);
                if s.removed > 0 {
                    out.deleted.push((root.clone(), s.freed));
                }
                stats.merge(s);
            }
        }
        Action::DeletePaths { paths, hardlinks } => {
            for path in paths {
                if ctx.cancel.is_cancelled() {
                    break;
                }
                let allowed =
                    safety::check_target(path, &ctx.env).and_then(|()| check_exclusions(path, ctx));
                if let Err(e) = allowed {
                    out.errors.push(e.to_string());
                    continue;
                }
                let s = fsutil::delete_tree(path, *hardlinks, &ctx.cancel);
                if s.removed > 0 {
                    out.deleted.push((path.clone(), s.freed));
                }
                stats.merge(s);
            }
        }
        Action::RunCommand { program, args } => match run_command(&ctx.env, program, args) {
            Ok(()) => {
                stats.freed = finding.bytes;
                stats.removed = finding.items;
            }
            Err(e) => out.errors.push(e.to_string()),
        },
        Action::Custom { .. } => match module.clean_custom(finding, ctx) {
            Ok(custom) => {
                return CleanOutcome {
                    finding_id: finding.id.clone(),
                    ..custom
                };
            }
            Err(e) => out.errors.push(e.to_string()),
        },
    }

    out.freed_bytes = stats.freed;
    out.removed_items = stats.removed;
    out.skipped_items = stats.skipped;
    out.errors.extend(stats.errors);
    out
}

/// Lee una tubería hasta el final en su propio hilo.
fn drain(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    })
}

/// Falla si `path` está excluida o contiene una exclusión.
fn check_exclusions(path: &Path, ctx: &ScanContext) -> Result<()> {
    if ctx.is_excluded(path) || ctx.contains_exclusion(path) {
        return Err(Error::Excluded(path.to_path_buf()));
    }
    Ok(())
}

/// Herramientas de Windows: siempre las de `System32`, nunca las del `PATH`.
/// Como administrador, un `dism.exe` puesto en otra carpeta del `PATH` se
/// ejecutaría con todos los permisos.
fn system_tool(env: &Env, program: &str) -> Option<PathBuf> {
    let rel = match program {
        "dism" => "dism.exe",
        "icacls" => "icacls.exe",
        "sc" => "sc.exe",
        "schtasks" => "schtasks.exe",
        "powershell" => r"WindowsPowerShell\v1.0\powershell.exe",
        _ => return None,
    };
    Some(env.windows_dir.join("System32").join(rel))
}

/// Busca un ejecutable en `PATH` respetando `PATHEXT` (`npm` → `npm.cmd`).
pub fn which(env: &Env, program: &str) -> Option<PathBuf> {
    let exts: Vec<String> = env
        .var("PATHEXT")
        .unwrap_or(".COM;.EXE;.BAT;.CMD")
        .split(';')
        .filter(|e| !e.is_empty())
        .map(str::to_owned)
        .collect();
    let has_ext = std::path::Path::new(program).extension().is_some();
    let path = env.var("PATH")?;
    for dir in std::env::split_paths(path) {
        if has_ext {
            let p = dir.join(program);
            if p.is_file() {
                return Some(p);
            }
        }
        for ext in &exts {
            let p = dir.join(format!("{program}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Ejecuta un programa sin ventana y devuelve error con su stderr si falla.
pub fn run_command(env: &Env, program: &str, args: &[String]) -> Result<()> {
    command_output(env, program, args).map(|_| ())
}

/// Como [`run_command`], pero devuelve lo que el programa escribió en stdout.
pub fn command_output(env: &Env, program: &str, args: &[String]) -> Result<String> {
    command_output_until(env, program, args, &CancelToken::new())
}

/// Como [`command_output`], pero termina el programa si se cancela. Sólo para
/// programas que leen: cortar uno que escribe puede dejar algo a medias.
pub fn command_output_until(
    env: &Env,
    program: &str,
    args: &[String],
    cancel: &CancelToken,
) -> Result<String> {
    let exe = system_tool(env, program)
        .filter(|p| p.is_file())
        .or_else(|| {
            system_tool(env, program)
                .is_none()
                .then(|| which(env, program))
                .flatten()
        })
        .ok_or_else(|| Error::Command {
            program: program.to_owned(),
            message: crate::i18n::t("error.not_in_path"),
        })?;
    let mut cmd = Command::new(&exe);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let failed = |e: std::io::Error| Error::Command {
        program: program.to_owned(),
        message: e.to_string(),
    };
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    // Las tuberías se leen en otros hilos: si se llenan, el programa se para.
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let status = loop {
        if let Some(s) = child.try_wait().map_err(failed)? {
            break s;
        }
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let output = Output {
        status,
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    };
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        Err(Error::Command {
            program: program.to_owned(),
            message: format!("{} {message}", output.status),
        })
    }
}
