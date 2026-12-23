//! Guardas que impiden limpiar rutas críticas aunque un módulo se equivoque.

use crate::context::path_within;
use crate::env::Env;
use crate::error::{Error, Result};
use std::path::{Component, Path};

/// Normaliza para comparar en Windows: minúsculas, `\` y sin separador final.
fn norm(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\").to_lowercase();
    s.trim_end_matches('\\').to_owned()
}

/// Unidad (o recurso de red) de una ruta, para comparar.
fn drive(path: &Path) -> Option<String> {
    match path.components().next() {
        Some(Component::Prefix(p)) => Some(p.as_os_str().to_string_lossy().to_lowercase()),
        _ => None,
    }
}

/// Carpetas de primer nivel que gestiona Windows, en cualquier unidad.
const SYSTEM_TOP: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "recovery",
    "boot",
    "efi",
    "windows",
    "windowsapps",
    "program files",
    "program files (x86)",
    "programdata",
    "users",
];

/// Falla si `path` no es un objetivo de limpieza aceptable.
///
/// Reglas:
/// - Debe ser absoluta y sin `..`; nunca la raíz de una unidad.
/// - Una carpeta de primer nivel (`D:\Temp`) sólo vale fuera de la unidad de
///   Windows, o si es la carpeta temporal del usuario; nunca las de Windows.
/// - No puede ser, **ni contener**, una carpeta base del usuario o del sistema
///   (perfil, AppData, Documentos aunque estén en otra unidad o en OneDrive…).
/// - No puede estar dentro de `System32`, `SysWOW64`, `WinSxS`, `servicing` o `Boot`.
pub fn check_target(path: &Path, env: &Env) -> Result<()> {
    let protected = || Err(Error::Protected(path.to_path_buf()));

    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return protected();
    }
    let names: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(n) => Some(n.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    let target = norm(path);
    match names.as_slice() {
        [] => return protected(),
        [top] => {
            let system_drive = drive(path) == drive(&env.windows_dir);
            if SYSTEM_TOP.contains(&top.as_str()) || (system_drive && target != norm(&env.temp)) {
                return protected();
            }
        }
        _ => {}
    }

    let home = &env.home;
    let bases = [
        home.join("AppData"),
        env.local_app_data.clone(),
        env.roaming_app_data.clone(),
        env.local_low(),
        home.join("Documents"),
        home.join("Desktop"),
        home.join("Downloads"),
        home.join("Pictures"),
        home.join("Music"),
        home.join("Videos"),
        home.join("OneDrive"),
        home.clone(),
        env.program_data.clone(),
        env.windows_dir.clone(),
        env.program_files.clone(),
        env.program_files_x86.clone(),
    ];
    if bases
        .iter()
        .chain(&env.user_folders)
        .any(|b| path_within(b, path))
    {
        return protected();
    }

    let w = &env.windows_dir;
    let forbidden_trees = [
        w.join("System32"),
        w.join("SysWOW64"),
        w.join("WinSxS"),
        w.join("servicing"),
        w.join("Boot"),
    ];
    for tree in &forbidden_trees {
        let t = norm(tree);
        if target == t || target.starts_with(&format!("{t}\\")) {
            return protected();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn env() -> Env {
        Env::sandbox(Path::new(r"C:\sb"))
    }

    #[test]
    fn rejects_roots_and_bases() {
        let e = env();
        for p in [
            r"C:\",
            r"C:\sb",
            r"relative\path",
            r"C:\sb\home",
            r"C:\sb\home\AppData\Local",
        ] {
            assert!(
                check_target(&PathBuf::from(p), &e).is_err(),
                "{p} debería estar protegida"
            );
        }
        assert!(check_target(&e.windows_dir.join(r"System32\drivers"), &e).is_err());
        assert!(check_target(&PathBuf::from(r"C:\sb\home\..\home\x"), &e).is_err());
    }

    #[test]
    fn accepts_caches() {
        let e = env();
        assert!(check_target(&e.temp, &e).is_ok());
        assert!(check_target(&e.windows_dir.join("Temp"), &e).is_ok());
        assert!(check_target(&e.local_app_data.join(r"pip\Cache"), &e).is_ok());
    }

    #[test]
    fn case_and_trailing_separator_insensitive() {
        let e = env();
        assert!(check_target(&PathBuf::from(r"c:\SB\HOME\appdata\"), &e).is_err());
    }

    #[test]
    fn top_level_folders_only_outside_the_windows_drive() {
        let mut e = env();
        let ok = |p: &str, e: &Env| check_target(Path::new(p), e).is_ok();
        // Cachés movidas a otra unidad (`TEMP=D:\Temp`, `PIP_CACHE_DIR=D:\pip`).
        assert!(ok(r"D:\Temp", &e));
        assert!(ok(r"D:\pip", &e));
        assert!(!ok(r"D:\", &e));
        assert!(!ok(r"D:\$RECYCLE.BIN", &e));
        assert!(!ok(r"D:\Program Files", &e));
        // En la unidad de Windows sólo la carpeta temporal del usuario.
        assert!(!ok(r"C:\Temp", &e));
        e.temp = PathBuf::from(r"C:\Temp");
        assert!(ok(r"C:\Temp", &e));
        assert!(!ok(r"C:\Otra", &e));
    }

    #[test]
    fn moved_user_folders_and_their_parents_are_protected() {
        let mut e = env();
        e.user_folders = vec![
            PathBuf::from(r"D:\Datos\Documentos"),
            PathBuf::from(r"C:\sb\home\OneDrive\Escritorio"),
        ];
        let ok = |p: &str| check_target(Path::new(p), &e).is_ok();
        assert!(!ok(r"D:\Datos\Documentos"));
        assert!(!ok(r"D:\Datos"), "contiene Documentos");
        assert!(!ok(r"C:\sb\home\OneDrive\Escritorio"));
        assert!(ok(r"D:\Datos\Documentos\web\node_modules"));
        assert!(ok(r"D:\Otros"));
    }
}
