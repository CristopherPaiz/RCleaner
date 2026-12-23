//! # crp-modules
//!
//! Catálogo de limpiadores. Cada submódulo expone `register(&mut Engine)`.
//! Convención de ids: `<categoría>.<nombre>` (`system.*`, `browser.*`, `dev.*`, `ai.*`)
//! para que los modos puedan seleccionarlos con `categoría.*`.
//!
//! Para añadir un limpiador basado en rutas basta un [`crp_core::PathRuleModule`];
//! ver `dev/caches.rs` como ejemplo.
// Todo el código de sistema (`unsafe`/FFI) vive sólo en crp-platform.
#![forbid(unsafe_code)]

pub mod ai;
pub mod browsers;
pub mod dev;
pub mod system;
pub mod windows;

use crp_core::settings::Recovery;
use crp_core::{AppPaths, Engine, Env, ScanContext, Settings};

/// Registra todos los módulos en un motor existente.
pub fn register_all(engine: &mut Engine) {
    system::register(engine);
    windows::register(engine);
    browsers::register(engine);
    dev::register(engine);
    ai::register(engine);
}

/// Motor con todos los módulos incluidos.
pub fn engine() -> Engine {
    let mut e = Engine::new();
    register_all(&mut e);
    e
}

/// Contexto real del sistema actual (sin ajustes de usuario).
pub fn system_context() -> ScanContext {
    let mut env = Env::from_system();
    env.steam_dir = crp_platform::registry::user_string(r"Software\Valve\Steam", "SteamPath")
        .map(|p| p.replace('/', "\\").into());
    ScanContext::new(env, crp_platform::is_elevated())
        .with_running(crp_platform::processes::running())
}

/// Rutas de ajustes/historial/modos del usuario actual.
pub fn app_paths() -> AppPaths {
    AppPaths::new(&Env::from_system())
}

/// Contexto real con los ajustes guardados del usuario. El segundo valor dice
/// si hubo que recuperarlos (o si se perdieron).
pub fn user_context() -> (ScanContext, Recovery) {
    let (settings, recovery) = Settings::recover(&app_paths().settings_file());
    (system_context().with_settings(&settings), recovery)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_follow_convention() {
        let e = super::engine();
        for m in e.metas() {
            let prefix = m.id.split('.').next().unwrap();
            assert!(
                ["system", "browser", "dev", "ai"].contains(&prefix),
                "id sin categoría válida: {}",
                m.id
            );
            assert!(!m.description.is_empty(), "{} sin descripción", m.id);
        }
    }

    #[test]
    fn every_mode_selects_something() {
        let e = super::engine();
        for mode in crp_core::modes::builtin() {
            assert!(
                !e.resolve(&mode.modules).is_empty(),
                "modo vacío: {}",
                mode.id
            );
        }
    }
}
