//! Comandos del analizador de espacio y del buscador de duplicados.
//!
//! Igual que en la limpieza, la UI sólo envía **ids** de nodos/archivos del
//! último análisis; las rutas las resuelve el backend. Lo que se elimina va a
//! la papelera o se borra para siempre (lo elige el usuario), pasa antes por
//! las guardas de seguridad y queda en el registro de borrados.

use crate::commands::{log_deletions, now_ticker};
use crate::state::{AppState, lock};
use crp_core::settings::unix_now;
use crp_core::{CancelToken, DeletionRecord, Env, Settings, path_within, safety, t, tf};
use crp_disk::dupes::{DupeOptions, DupeProgress, DupeReport, Stale, find};
use crp_disk::protect;
use crp_disk::tree::{
    Crumb, Entry, FileEntry, NodeId, ScanOptions, ScanProgress, Summary, Treemap, ViewNode, scan,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

const DISK_EVENT: &str = "crp://disk";
const DUPES_EVENT: &str = "crp://dupes";
const DELETE_EVENT: &str = "crp://delete";
/// Elementos que se mandan juntos a la papelera (lotes = más rápido).
const RECYCLE_CHUNK: usize = 16;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize, Default)]
pub struct DeleteResult {
    freed_bytes: u64,
    removed: usize,
    /// Lo que se eliminó (para enseñarlo al terminar).
    removed_paths: Vec<PathBuf>,
    errors: Vec<String>,
}

/// Qué se puede eliminar desde Espacio y Duplicados:
///
/// - Nunca lo que bloquea `safety::check_target` (raíces de unidad, la carpeta
///   de Windows o el perfil enteros…) ni las exclusiones del usuario.
/// - Archivos y carpetas de Windows (`crp_disk::protect`) y lo que hay en
///   Windows, Program Files o ProgramData, sólo si el usuario activó
///   "archivos de sistema" en Ajustes (y confirmó cada uno en la UI).
///
/// `system` = tiene el atributo de sistema.
fn deletable(path: &Path, system: bool, env: &Env, settings: &Settings) -> Result<(), String> {
    safety::check_target(path, env).map_err(err)?;
    if settings.exclusions.iter().any(|e| path_within(path, e)) {
        return Err(tf("app.excluded_path", &[("path", &path.display())]));
    }
    // Borrar la carpeta de fuera se llevaría la excluida.
    if let Some(e) = settings.exclusions.iter().find(|e| path_within(e, path)) {
        return Err(tf(
            "app.contains_excluded",
            &[("path", &path.display()), ("excluded", &e.display())],
        ));
    }
    if settings.allow_system {
        return Ok(());
    }
    if let Some(why) = protect::reason(path, system, env) {
        return Err(format!("{}: {why}", path.display()));
    }
    let system = [
        &env.windows_dir,
        &env.program_files,
        &env.program_files_x86,
        &env.program_data,
    ];
    if system.iter().any(|s| path_within(path, s)) {
        return Err(tf("app.system_path", &[("path", &path.display())]));
    }
    Ok(())
}

fn is_system(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & protect::SYSTEM_ATTRIBUTE != 0
}

#[derive(Serialize, Clone)]
struct DeleteProgress {
    done: usize,
    total: usize,
    current: Option<PathBuf>,
}

/// Qué pasó con una ruta al eliminarla.
struct Deleted {
    path: PathBuf,
    /// Bytes que se sabe que se liberaron (sólo en borrado definitivo).
    freed: u64,
    /// `None` = ya no existe.
    error: Option<String>,
}

/// Elimina `paths` (papelera o definitivo) emitiendo el progreso. Se detiene
/// si se cancela `token`; lo que no llegó a tocar no sale en el resultado.
fn delete_all(
    app: &AppHandle,
    paths: Vec<PathBuf>,
    permanent: bool,
    token: &CancelToken,
) -> Vec<Deleted> {
    let total = paths.len();
    let emit = |done: usize, current: Option<&PathBuf>| {
        let _ = app.emit(
            DELETE_EVENT,
            DeleteProgress {
                done,
                total,
                current: current.cloned(),
            },
        );
    };
    let mut out: Vec<Deleted> = Vec::with_capacity(total);
    if permanent {
        for (i, path) in paths.into_iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            emit(i, Some(&path));
            out.push(delete_forever(path, token));
        }
    } else {
        for chunk in paths.chunks(RECYCLE_CHUNK) {
            if token.is_cancelled() {
                break;
            }
            emit(out.len(), chunk.first());
            token.set_current(&chunk[0]);
            out.extend(recycle(chunk).into_iter().map(|(path, r)| Deleted {
                error: r.err().or_else(|| still_there(&path)),
                path,
                freed: 0,
            }));
        }
    }
    emit(out.len(), None);
    out
}

fn delete_forever(path: PathBuf, token: &CancelToken) -> Deleted {
    let stats = crp_core::fsutil::delete_path(&path, token);
    let error =
        still_there(&path).map(|generic| stats.errors.into_iter().next().unwrap_or(generic));
    Deleted {
        path,
        freed: stats.freed,
        error,
    }
}

/// Mensaje si la ruta sigue en el disco.
fn still_there(path: &Path) -> Option<String> {
    std::fs::symlink_metadata(path)
        .is_ok()
        .then(|| tf("app.not_removed", &[("path", &path.display())]))
}

/// Manda a la papelera; si el lote falla, reintenta de uno en uno para saber cuáles.
fn recycle(paths: &[PathBuf]) -> Vec<(PathBuf, Result<(), String>)> {
    if crp_platform::recycle_bin::send(paths).is_ok() {
        return paths.iter().map(|p| (p.clone(), Ok(()))).collect();
    }
    paths
        .iter()
        .map(|p| {
            let r = if !p.exists() {
                Ok(()) // ya se movió en el intento por lotes
            } else {
                crp_platform::recycle_bin::send(std::slice::from_ref(p))
                    .map_err(|e| format!("{}: {e}", p.display()))
            };
            (p.clone(), r)
        })
        .collect()
}

/// Abre la carpeta, o la carpeta que contiene el archivo con el archivo
/// seleccionado. `explorer.exe` no entiende `"/select,ruta"` entre comillas
/// (lo que hace `Command::arg` si hay espacios) y abre "Documentos", así que
/// el argumento se pasa tal cual: `/select,"ruta"`.
pub fn open_in_explorer(path: &Path) -> CmdResult<()> {
    use std::os::windows::process::CommandExt;
    let quoted = format!("\"{}\"", path.display());
    let arg = if path.is_dir() {
        quoted
    } else {
        format!("/select,{quoted}")
    };
    // Ruta completa: nunca un `explorer.exe` de otra carpeta.
    std::process::Command::new(Env::from_system().windows_dir.join("explorer.exe"))
        .raw_arg(arg)
        .spawn()
        .map_err(err)?;
    Ok(())
}

/// Emite el progreso cada 150 ms mientras `running` sea verdadero.
fn ticker(app: AppHandle, progress: Arc<ScanProgress>, running: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while running.load(Ordering::Relaxed) {
            let _ = app.emit(DISK_EVENT, progress.snapshot());
            std::thread::sleep(Duration::from_millis(150));
        }
    });
}

// ── Analizador ─────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn disk_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CmdResult<Summary> {
    if !path.is_absolute() {
        return Err(t("app.bad_path"));
    }
    let _busy = state.busy();
    let cancel = AppState::restart_token(&state.disk_cancel);
    let current = cancel.clone();
    // Las exclusiones sí se recorren (cuentan en el espacio): se marcan en la
    // lista y no se pueden eliminar.
    let opts = ScanOptions::default();
    let progress = Arc::new(ScanProgress::default());
    let running = Arc::new(AtomicBool::new(true));
    ticker(app, progress.clone(), running.clone());

    let result =
        tauri::async_runtime::spawn_blocking(move || scan(&path, &opts, &cancel, &progress)).await;
    running.store(false, Ordering::Relaxed);

    let tree = result.map_err(err)?.map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => t("app.no_permission"),
        _ => e.to_string(),
    })?;
    let summary = tree.summary().clone();
    let mut disk = lock(&state.disk);
    // Si mientras tanto se pidió otro análisis, éste ya no vale: reemplazar el
    // árbol haría que los ids que ve la UI apunten a otros archivos.
    if current.is_cancelled() {
        return Err(t("app.scan_cancelled"));
    }
    *disk = Some(tree);
    Ok(summary)
}

/// Resumen del último análisis (para volver a la vista sin repetirlo).
#[tauri::command]
pub fn disk_summary(state: State<'_, AppState>) -> Option<Summary> {
    lock(&state.disk).as_ref().map(|t| t.summary().clone())
}

#[tauri::command]
pub fn disk_view(state: State<'_, AppState>, id: NodeId, depth: u32) -> Option<ViewNode> {
    lock(&state.disk)
        .as_ref()
        .and_then(|t| t.view(id, depth.clamp(1, 8), 0.004))
}

/// Mapa de rectángulos bajo `id` (hasta archivos; lo diminuto, agrupado).
#[tauri::command]
pub fn disk_treemap(state: State<'_, AppState>, id: NodeId) -> Option<Treemap> {
    lock(&state.disk)
        .as_ref()
        .and_then(|t| t.treemap(id, 50_000, 1.0 / 400_000.0))
}

/// `true` si `path` está en las exclusiones del usuario.
fn excluded(state: &AppState, path: &Path) -> bool {
    lock(&state.settings)
        .exclusions
        .iter()
        .any(|e| path_within(path, e))
}

#[tauri::command]
pub fn disk_children(state: State<'_, AppState>, id: NodeId) -> Vec<Entry> {
    let guard = lock(&state.disk);
    let Some(tree) = guard.as_ref() else {
        return Vec::new();
    };
    let mut entries = tree.children(id, 500);
    if !lock(&state.settings).exclusions.is_empty() {
        for e in &mut entries {
            e.excluded = tree.path(e.id).is_some_and(|p| excluded(&state, &p));
        }
    }
    entries
}

/// Un nodo cualquiera (clic derecho en los gráficos).
#[tauri::command]
pub fn disk_entry(state: State<'_, AppState>, id: NodeId) -> Option<Entry> {
    let guard = lock(&state.disk);
    let tree = guard.as_ref()?;
    let n = tree.node(id)?;
    Some(Entry {
        id,
        name: n.name.to_string(),
        size: n.size,
        items: n.items,
        kind: n.kind,
        modified: n.modified,
        protected: tree.protection(id),
        excluded: tree.path(id).is_some_and(|p| excluded(&state, &p)),
    })
}

/// Ruta completa de un nodo (para copiarla o añadirla a exclusiones).
#[tauri::command]
pub fn disk_path(state: State<'_, AppState>, id: NodeId) -> Option<PathBuf> {
    lock(&state.disk).as_ref().and_then(|t| t.path(id))
}

#[tauri::command]
pub fn disk_crumbs(state: State<'_, AppState>, id: NodeId) -> Vec<Crumb> {
    lock(&state.disk)
        .as_ref()
        .map(|t| t.ancestors(id))
        .unwrap_or_default()
}

#[tauri::command]
pub fn disk_largest(state: State<'_, AppState>, id: NodeId, ext: Option<String>) -> Vec<FileEntry> {
    let mut files = lock(&state.disk)
        .as_ref()
        .map(|t| t.largest_files_of(id, 200, ext.as_deref()))
        .unwrap_or_default();
    for f in &mut files {
        f.excluded = excluded(&state, &f.path);
    }
    files
}

#[tauri::command]
pub fn disk_reveal(state: State<'_, AppState>, id: NodeId) -> CmdResult<()> {
    let path = lock(&state.disk)
        .as_ref()
        .and_then(|t| t.path(id))
        .ok_or_else(|| t("app.unknown_item"))?;
    open_in_explorer(&path)
}

#[tauri::command]
pub async fn disk_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<NodeId>,
    permanent: bool,
) -> CmdResult<DeleteResult> {
    let env = Env::from_system();
    let settings = lock(&state.settings).clone();
    let mut result = DeleteResult::default();
    let mut targets: Vec<(NodeId, PathBuf)> = Vec::new();
    {
        let guard = lock(&state.disk);
        let tree = guard.as_ref().ok_or_else(|| t("app.no_analysis"))?;
        for id in ids {
            let Some(path) = tree.path(id).filter(|_| tree.is_attached(id)) else {
                result.errors.push(t("app.item_gone"));
                continue;
            };
            let system = tree.node(id).is_some_and(|n| n.system);
            match deletable(&path, system, &env, &settings) {
                Ok(()) => targets.push((id, path)),
                Err(e) => result.errors.push(e),
            }
        }
    }
    // Si se eligieron una carpeta y algo dentro de ella, basta con la carpeta.
    let all: Vec<PathBuf> = targets.iter().map(|(_, p)| p.clone()).collect();
    targets.retain(|(_, p)| !all.iter().any(|o| o != p && path_within(p, o)));

    let paths: Vec<PathBuf> = targets.iter().map(|(_, p)| p.clone()).collect();
    let _busy = state.busy_deleting();
    let token = AppState::fresh_token(&state.delete_cancel);
    let ticker = now_ticker(app.clone(), token.clone());
    let outcomes =
        tauri::async_runtime::spawn_blocking(move || delete_all(&app, paths, permanent, &token))
            .await;
    ticker.store(false, Ordering::Relaxed);
    let outcomes = outcomes.map_err(err)?;

    let now = unix_now();
    let mut records = Vec::new();
    {
        let mut guard = lock(&state.disk);
        let tree = guard.as_mut().ok_or_else(|| t("app.analysis_dropped"))?;
        for ((id, _), d) in targets.into_iter().zip(outcomes) {
            let bytes = if d.error.is_none() {
                result.removed += 1;
                result.removed_paths.push(d.path.clone());
                tree.remove(id).unwrap_or(0)
            } else {
                // A medias: el árbol se queda sólo con lo que sigue ahí.
                tree.prune_missing(id).max(d.freed)
            };
            result.freed_bytes += bytes;
            if d.error.is_none() || bytes > 0 {
                records.push(DeletionRecord {
                    timestamp: now,
                    source: "space".into(),
                    path: d.path,
                    bytes,
                    permanent,
                });
            }
            result.errors.extend(d.error);
        }
    }
    log_deletions(&state, &records);
    Ok(result)
}

// ── Duplicados ─────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn dupes_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<PathBuf>,
    min_size: u64,
    include_system: bool,
) -> CmdResult<DupeReport> {
    let roots: Vec<PathBuf> = roots
        .into_iter()
        .filter(|r| r.is_absolute() && r.is_dir())
        .collect();
    if roots.is_empty() {
        return Err(t("app.pick_existing_folder"));
    }
    let mut opts = DupeOptions::new(roots);
    opts.min_size = min_size.max(1);
    opts.exclusions = lock(&state.settings).exclusions.clone();
    if include_system {
        opts.skip_dirs.clear();
    }
    let _busy = state.busy();
    let cancel = AppState::restart_token(&state.dupes_cancel);
    let current = cancel.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let progress = move |p: DupeProgress| {
            let _ = app.emit(DUPES_EVENT, p);
        };
        let rep = find(&opts, &cancel, &progress);
        (!cancel.is_cancelled()).then_some(rep)
    })
    .await
    .map_err(err)?
    .ok_or_else(|| t("app.search_cancelled"))?;

    let mut slot = lock(&state.dupes);
    if current.is_cancelled() {
        return Err(t("app.search_cancelled"));
    }
    *slot = Some(report.clone());
    Ok(report)
}

/// Ruta completa de un archivo de Duplicados.
#[tauri::command]
pub fn dupes_path(state: State<'_, AppState>, id: u32) -> Option<PathBuf> {
    lock(&state.dupes)
        .as_ref()
        .and_then(|r| r.find(id).map(|(_, f)| f.path.clone()))
}

#[tauri::command]
pub fn dupes_reveal(state: State<'_, AppState>, id: u32) -> CmdResult<()> {
    let path = lock(&state.dupes)
        .as_ref()
        .and_then(|r| r.find(id).map(|(_, f)| f.path.clone()))
        .ok_or_else(|| t("app.unknown_file"))?;
    open_in_explorer(&path)
}

#[tauri::command]
pub async fn dupes_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<u32>,
    permanent: bool,
) -> CmdResult<DeleteResult> {
    let env = Env::from_system();
    let settings = lock(&state.settings).clone();
    let wanted: HashSet<u32> = ids.into_iter().collect();
    let mut result = DeleteResult::default();
    let mut targets: Vec<(u32, PathBuf, u64)> = Vec::new();
    {
        let guard = lock(&state.dupes);
        let rep = guard.as_ref().ok_or_else(|| t("app.no_search"))?;
        // Nunca borrar todas las copias de un grupo.
        let mut per_group: HashMap<usize, usize> = HashMap::new();
        for &id in &wanted {
            let (g, f) = rep.find(id).ok_or_else(|| t("app.file_gone"))?;
            *per_group.entry(g).or_default() += 1;
            let system = std::fs::symlink_metadata(&f.path).is_ok_and(|m| is_system(&m));
            let checked = deletable(&f.path, system, &env, &settings).and_then(|()| {
                // El informe es de cuando se buscó: comprobar en el disco que
                // queda otra copia intacta.
                rep.check_before_delete(id, &wanted).map_err(|s| {
                    let key = match s {
                        Stale::Changed => "app.dupe_changed",
                        Stale::LastCopy => "app.dupe_last_copy",
                    };
                    tf(key, &[("path", &f.path.display())])
                })
            });
            match checked {
                Ok(()) => targets.push((id, f.path.clone(), rep.groups[g].size)),
                Err(e) => result.errors.push(e),
            }
        }
        if per_group
            .iter()
            .any(|(&g, &n)| n >= rep.groups[g].files.len())
        {
            return Err(t("app.keep_one_copy"));
        }
    }

    let paths: Vec<PathBuf> = targets.iter().map(|(_, p, _)| p.clone()).collect();
    let _busy = state.busy_deleting();
    let token = AppState::fresh_token(&state.delete_cancel);
    let ticker = now_ticker(app.clone(), token.clone());
    let outcomes =
        tauri::async_runtime::spawn_blocking(move || delete_all(&app, paths, permanent, &token))
            .await;
    ticker.store(false, Ordering::Relaxed);
    let outcomes = outcomes.map_err(err)?;

    let now = unix_now();
    let mut records = Vec::new();
    let mut removed = HashSet::new();
    for ((id, _, size), d) in targets.into_iter().zip(outcomes) {
        if let Some(e) = d.error {
            result.errors.push(e);
            continue;
        }
        removed.insert(id);
        result.freed_bytes += size;
        result.removed += 1;
        result.removed_paths.push(d.path.clone());
        records.push(DeletionRecord {
            timestamp: now,
            source: "dupes".into(),
            path: d.path,
            bytes: size,
            permanent,
        });
    }
    if let Some(rep) = lock(&state.dupes).as_mut() {
        rep.forget(&removed);
    }
    log_deletions(&state, &records);
    Ok(result)
}

/// Último resultado de duplicados (tras borrar, ya sin lo eliminado).
#[tauri::command]
pub fn dupes_report(state: State<'_, AppState>) -> Option<DupeReport> {
    lock(&state.dupes).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_folders_and_their_parents_are_not_deletable() {
        let env = Env::sandbox(Path::new(r"C:\sb"));
        let settings = Settings {
            exclusions: vec![r"D:\Fotos\2020".into()],
            ..Default::default()
        };
        let ok = |p: &str| deletable(Path::new(p), false, &env, &settings).is_ok();
        assert!(!ok(r"D:\Fotos\2020"));
        assert!(!ok(r"D:\Fotos\2020\enero"));
        assert!(!ok(r"D:\Fotos"), "se llevaría la excluida");
        assert!(ok(r"D:\Fotos\2021"));
    }

    #[test]
    fn partial_deletions_report_what_was_freed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("x");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a"), [0u8; 30]).unwrap();
        std::fs::write(dir.join("b"), [0u8; 5]).unwrap();
        // Abierto sin compartir: Windows no deja borrarlo.
        let open = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(dir.join("b"))
                .unwrap()
        };
        let r = delete_forever(dir.clone(), &CancelToken::new());
        assert_eq!(r.freed, 30);
        assert!(r.error.is_some());
        drop(open);
        let r = delete_forever(dir, &CancelToken::new());
        assert!(r.error.is_none() && r.freed == 5);
    }
}
