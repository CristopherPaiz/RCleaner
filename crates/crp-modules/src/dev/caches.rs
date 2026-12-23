//! Cachés globales de gestores de paquetes y editores.
//!
//! Cada caché respeta su variable de entorno (`PIP_CACHE_DIR`, `CARGO_HOME`…)
//! y si no existe usa la ruta por defecto en Windows.
//!
//! Lo que obliga a descargar o compilar de nuevo es **Moderado**: se ofrece,
//! pero no se premarca.

use crp_core::rules::glob_under;
use crp_core::{
    CancelToken, Category, Engine, ModuleMeta, PathRuleModule, Risk, ScanContext, Target, tf,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// `$VAR` si está definida, si no `default`.
fn env_or(ctx: &ScanContext, var: &str, default: PathBuf) -> PathBuf {
    ctx.env.var_path(var).unwrap_or(default)
}

fn dev(id: &str) -> ModuleMeta {
    ModuleMeta::new(id, Category::Dev)
}

/// Caché de descargas: se regenera, pero cuesta tiempo y conexión.
fn downloads(id: &str) -> ModuleMeta {
    dev(id).risk(Risk::Moderate)
}

/// Artefactos de `~/.m2/repository` que no vinieron de internet: lo publicado
/// con `mvn install` o `publishToMavenLocal`. No se pueden volver a descargar.
///
/// Maven apunta en `_remote.repositories` de dónde salió cada archivo
/// (`x-1.0.jar>central=`); si lo generó el usuario, el repositorio va vacío
/// (`x-1.0.jar>=`) o el archivo no existe. Se devuelve la carpeta del artefacto
/// (con todas sus versiones y su `maven-metadata-local.xml`).
fn maven_local_artifacts(repo: &Path, cancel: &CancelToken) -> Vec<PathBuf> {
    const PACKAGES: [&str; 6] = ["pom", "jar", "war", "ear", "aar", "zip"];
    let mut versions = HashSet::new();
    let mut keep = Vec::new();
    for e in WalkDir::new(repo).follow_links(false).into_iter().flatten() {
        if cancel.is_cancelled() {
            break;
        }
        let is_package = e.file_type().is_file()
            && e.path()
                .extension()
                .is_some_and(|x| PACKAGES.iter().any(|p| x.eq_ignore_ascii_case(p)));
        let Some(version) = e.path().parent().filter(|_| is_package) else {
            continue;
        };
        if !versions.insert(version.to_path_buf()) || downloaded(version) {
            continue;
        }
        let artifact = version.parent().filter(|a| *a != repo).unwrap_or(version);
        if !keep.iter().any(|k| k == artifact) {
            keep.push(artifact.to_path_buf());
        }
    }
    keep
}

/// ¿Todo lo de esta versión se descargó de un repositorio remoto?
fn downloaded(version: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(version.join("_remote.repositories")) else {
        return false;
    };
    let mut entries = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .peekable();
    entries.peek().is_some()
        && entries.all(|l| {
            l.split_once('>')
                .is_some_and(|(_, repo)| !repo.trim_end_matches('=').is_empty())
        })
}

pub fn register(e: &mut Engine) {
    // ── Python ──────────────────────────────────────────────────────────────
    e.register(PathRuleModule::new(downloads("dev.pip"), |ctx| {
        let l = &ctx.env.local_app_data;
        vec![Target::contents(
            "cache",
            [env_or(ctx, "PIP_CACHE_DIR", l.join(r"pip\Cache"))],
        )]
    }));
    e.register(PathRuleModule::new(downloads("dev.uv"), |ctx| {
        let def = ctx.env.local_app_data.join(r"uv\cache");
        vec![Target::contents("cache", [env_or(ctx, "UV_CACHE_DIR", def)]).hardlinks()]
    }));
    // Sólo las descargas: en la misma carpeta están los entornos virtuales de
    // los proyectos (`virtualenvs`), que no son una caché.
    e.register(PathRuleModule::new(downloads("dev.poetry"), |ctx| {
        let def = ctx.env.local_app_data.join(r"pypoetry\Cache");
        let base = env_or(ctx, "POETRY_CACHE_DIR", def);
        vec![Target::contents(
            "cache",
            ["cache", "artifacts"].map(|d| base.join(d)),
        )]
    }));
    e.register(PathRuleModule::new(dev("dev.conda"), |ctx| {
        let h = &ctx.env.home;
        let mut roots: Vec<PathBuf> = [
            "anaconda3",
            "miniconda3",
            "miniforge3",
            "mambaforge",
            ".conda",
        ]
        .iter()
        .map(|d| h.join(d).join("pkgs"))
        .collect();
        if let Some(dirs) = ctx.env.var("CONDA_PKGS_DIRS") {
            roots.extend(std::env::split_paths(dirs));
        }
        vec![
            Target::contents("tarballs", roots)
                .names(&["*.conda", "*.tar.bz2"])
                .max_depth(1),
        ]
    }));

    // ── JavaScript ──────────────────────────────────────────────────────────
    e.register(PathRuleModule::new(downloads("dev.npm"), |ctx| {
        let def = ctx.env.local_app_data.join("npm-cache");
        vec![Target::contents(
            "cache",
            [
                env_or(ctx, "NPM_CONFIG_CACHE", def),
                ctx.env.roaming_app_data.join("npm-cache"),
            ],
        )]
    }));
    e.register(PathRuleModule::new(
        dev("dev.pnpm").risk(Risk::Moderate),
        |ctx| {
            let l = &ctx.env.local_app_data;
            vec![
                Target::contents("store", [l.join(r"pnpm\store"), l.join("pnpm-store")])
                    .hardlinks(),
            ]
        },
    ));
    e.register(PathRuleModule::new(downloads("dev.yarn"), |ctx| {
        let def = ctx.env.local_app_data.join(r"Yarn\Cache");
        vec![Target::contents(
            "cache",
            [
                env_or(ctx, "YARN_CACHE_FOLDER", def),
                ctx.env.home.join(r".yarn\berry\cache"),
            ],
        )]
    }));
    e.register(PathRuleModule::new(downloads("dev.bun"), |ctx| {
        let def = ctx.env.home.join(r".bun\install\cache");
        vec![Target::contents("cache", [env_or(ctx, "BUN_INSTALL_CACHE_DIR", def)]).hardlinks()]
    }));

    // ── Rust / Go / JVM / .NET ──────────────────────────────────────────────
    e.register(PathRuleModule::new(
        dev("dev.cargo").risk(Risk::Moderate),
        |ctx| {
            let c = env_or(ctx, "CARGO_HOME", ctx.env.home.join(".cargo"));
            vec![Target::contents(
                "registry",
                [
                    c.join(r"registry\cache"),
                    c.join(r"registry\src"),
                    c.join(r"git\checkouts"),
                ],
            )]
        },
    ));
    e.register(PathRuleModule::new(downloads("dev.go"), |ctx| {
        // `GOPATH` puede ser una lista; los módulos van en la primera.
        let gopath = ctx
            .env
            .var("GOPATH")
            .and_then(|v| std::env::split_paths(v).find(|p| !p.as_os_str().is_empty()))
            .unwrap_or_else(|| ctx.env.home.join("go"));
        vec![
            Target::contents(
                "build",
                [env_or(
                    ctx,
                    "GOCACHE",
                    ctx.env.local_app_data.join("go-build"),
                )],
            ),
            Target::contents("mod", [env_or(ctx, "GOMODCACHE", gopath.join(r"pkg\mod"))]),
        ]
    }));
    e.register(PathRuleModule::new(
        dev("dev.gradle").risk(Risk::Moderate),
        |ctx| {
            let g = env_or(ctx, "GRADLE_USER_HOME", ctx.env.home.join(".gradle"));
            vec![
                Target::contents("caches", [g.join("caches")]),
                Target::contents("wrapper", [g.join(r"wrapper\dists")]),
                Target::contents("daemon", [g.join("daemon")])
                    .names(&["*.log", "*.out.log"])
                    .risk(Risk::Safe),
            ]
        },
    ));
    e.register(PathRuleModule::new(
        dev("dev.maven").risk(Risk::Moderate),
        |ctx| {
            let repo = ctx.env.home.join(r".m2\repository");
            let local = maven_local_artifacts(&repo, &ctx.cancel);
            vec![Target::contents("repo", [repo]).keep(local)]
        },
    ));
    e.register(PathRuleModule::new(downloads("dev.nuget"), |ctx| {
        let l = &ctx.env.local_app_data;
        vec![
            Target::contents(
                "http",
                [l.join(r"NuGet\v3-cache"), l.join(r"NuGet\plugins-cache")],
            ),
            Target::contents(
                "packages",
                [env_or(
                    ctx,
                    "NUGET_PACKAGES",
                    ctx.env.home.join(r".nuget\packages"),
                )],
            ),
        ]
    }));

    // ── Editores ────────────────────────────────────────────────────────────
    e.register(PathRuleModule::new(
        dev("dev.editors").closes(&["code.exe", "cursor.exe", "vscodium.exe", "windsurf.exe"]),
        |ctx| {
            const EDITORS: [(&str, &str); 4] = [
                ("Code", "VS Code"),
                ("Cursor", "Cursor"),
                ("VSCodium", "VSCodium"),
                ("Windsurf", "Windsurf"),
            ];
            const SUB: [&str; 7] = [
                "Cache",
                "CachedData",
                "CachedExtensionVSIXs",
                "Code Cache",
                "GPUCache",
                "logs",
                r"Crashpad\completed",
            ];
            EDITORS
                .iter()
                .map(|(dir, name)| {
                    let base = ctx.env.roaming_app_data.join(dir);
                    Target::contents(dir, SUB.map(|s| base.join(s)))
                        .label(tf("module.dev.editors.cache_of", &[("name", name)]))
                })
                .collect()
        },
    ));
    e.register(PathRuleModule::new(
        dev("dev.jetbrains").risk(Risk::Moderate).closes(&[
            "idea64.exe",
            "pycharm64.exe",
            "webstorm64.exe",
            "rider64.exe",
            "clion64.exe",
            "goland64.exe",
            "rustrover64.exe",
            "phpstorm64.exe",
            "datagrip64.exe",
        ]),
        |ctx| {
            let base = ctx.env.local_app_data.join("JetBrains");
            let mut roots = glob_under(&base, r"*\caches");
            roots.extend(glob_under(&base, r"*\log"));
            vec![Target::contents("caches", roots)]
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crp_core::{CleanOptions, Env, NoProgress, ScanReport};
    use std::fs;

    fn write(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn scan_and_clean(ctx: &ScanContext, module: &str) -> ScanReport {
        let mut e = Engine::new();
        register(&mut e);
        let r = e.scan(&[module.into()], ctx, &NoProgress);
        e.clean(&r.findings, CleanOptions::default(), ctx, &NoProgress);
        r
    }

    #[test]
    fn poetry_keeps_virtualenvs() {
        let d = tempfile::tempdir().unwrap();
        let env = Env::sandbox(d.path());
        let base = env.local_app_data.join(r"pypoetry\Cache");
        let venv = base.join(r"virtualenvs\app-py3.12\Scripts\python.exe");
        let wheel = base.join(r"artifacts\a1\x.whl");
        write(&venv, "exe");
        write(&wheel, "whl");
        write(&base.join(r"cache\repositories\pypi\x"), "json");
        let r = scan_and_clean(&ScanContext::new(env, false), "dev.poetry");
        assert_eq!(r.total_bytes(), 7);
        assert!(venv.exists());
        assert!(!wheel.exists());
    }

    #[test]
    fn maven_keeps_what_the_user_installed() {
        let d = tempfile::tempdir().unwrap();
        let env = Env::sandbox(d.path());
        let repo = env.home.join(r".m2\repository");
        let artifact = |path: &str, origin: Option<&str>| {
            let dir = repo.join(path);
            write(&dir.join("x.jar"), "jar");
            write(&dir.join("x.pom"), "pom");
            if let Some(o) = origin {
                let text = format!("#NOTE\n#fecha\nx.jar>{o}=\nx.pom>{o}=\n");
                write(&dir.join("_remote.repositories"), &text);
            }
            dir
        };
        let central = artifact(r"org\slf4j\slf4j-api\2.0", Some("central"));
        let mine = artifact(r"es\cpaiz\lib\1.0", Some(""));
        let gradle = artifact(r"es\cpaiz\otra\1.0", None);
        let meta = repo.join(r"es\cpaiz\lib\maven-metadata-local.xml");
        write(&meta, "xml");
        scan_and_clean(&ScanContext::new(env, false), "dev.maven");
        assert!(!central.exists());
        assert!(mine.join("x.jar").exists() && meta.exists());
        assert!(gradle.join("x.jar").exists());
    }

    #[test]
    fn go_uses_the_first_gopath() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        write(&a.join(r"pkg\mod\m.go"), "xx");
        write(&b.join(r"pkg\mod\m.go"), "x");
        let env =
            Env::sandbox(d.path()).with_var("GOPATH", format!("{};{}", a.display(), b.display()));
        let mut e = Engine::new();
        register(&mut e);
        let r = e.scan(
            &["dev.go".into()],
            &ScanContext::new(env, false),
            &NoProgress,
        );
        assert_eq!(r.total_bytes(), 2);
    }

    #[test]
    fn nothing_that_must_be_downloaded_again_is_preselected() {
        let mut e = Engine::new();
        register(&mut e);
        for id in [
            "pip", "uv", "poetry", "npm", "pnpm", "yarn", "bun", "cargo", "go", "gradle", "maven",
            "nuget",
        ] {
            let m = e.module(&format!("dev.{id}")).unwrap();
            assert_eq!(m.meta().risk, Risk::Moderate, "{id}");
        }
    }
}
