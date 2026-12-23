//! Ajustes del usuario e historial de limpiezas, en `%APPDATA%\RCleaner`.
//!
//! ```text
//! %APPDATA%\RCleaner\
//!   settings.json   carpetas de proyectos, exclusiones, modo por defecto
//!   settings.bak    copia de lo último guardado (por si se daña el anterior)
//!   history.json    últimas limpiezas (fecha, modo, espacio liberado)
//!   deleted.log     registro de todo lo eliminado (una línea JSON por ruta)
//!   modes\*.toml    modos personalizados
//! ```

use crate::env::Env;
use crate::error::{Error, Result};
use crate::i18n::{t, tf};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Máximo de entradas guardadas en el historial.
const HISTORY_MAX: usize = 500;
/// Registros de borrado que se guardan por defecto.
pub const DELETION_LOG_DEFAULT: u32 = 10_000;
/// Tope del registro de borrados que se puede elegir.
pub const DELETION_LOG_MAX: u32 = 100_000;

/// Segundos desde 1970 (UTC).
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Ubicación de los archivos de la app.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config_dir: PathBuf,
}

impl AppPaths {
    pub fn new(env: &Env) -> Self {
        let config_dir = env.roaming_app_data.join("RCleaner");
        // La app se llamaba Clean-CRP: conservar sus ajustes, historial y modos.
        let legacy = env.roaming_app_data.join("CleanCRP");
        if legacy.is_dir() && !config_dir.exists() {
            let _ = std::fs::rename(&legacy, &config_dir);
        }
        Self { config_dir }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn history_file(&self) -> PathBuf {
        self.config_dir.join("history.json")
    }

    pub fn modes_dir(&self) -> PathBuf {
        self.config_dir.join("modes")
    }

    pub fn deletions_file(&self) -> PathBuf {
        self.config_dir.join("deleted.log")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Carpetas de proyectos. Vacío = detección automática.
    pub dev_roots: Vec<PathBuf>,
    /// Rutas que nunca se limpian (ni lo que hay dentro).
    pub exclusions: Vec<PathBuf>,
    /// Modo seleccionado al abrir la app.
    pub default_mode: Option<String>,
    /// Código de idioma (`es`, `en`…). `None` = el del sistema.
    pub language: Option<String>,
    /// `light` / `dark`. `None` = el del sistema.
    pub theme: Option<String>,
    /// Abrir siempre como administrador (Windows lo pide al iniciar).
    pub always_admin: bool,
    /// Al minimizar, ocultar la ventana en la bandeja del sistema.
    pub tray: bool,
    /// Iniciar con Windows (en la bandeja).
    pub autostart: bool,
    /// Análisis periódico en segundo plano.
    pub background: Background,
    /// Permitir elegir archivos de Windows protegidos en Espacio y
    /// Duplicados. Cada uno pide confirmar que el usuario asume el riesgo.
    pub allow_system: bool,
    /// Ya se completó el asistente de la primera vez.
    pub onboarded: bool,
    /// Cuántos borrados guardar en `deleted.log` (los más recientes).
    /// `0` = no guardar registro.
    pub deletion_log: u32,
    /// Ofrecer cookies e historial de los navegadores (nunca premarcados).
    pub privacy: bool,
    /// Buscar una versión nueva al abrir la app.
    pub check_updates: bool,
    /// Analizar las actualizaciones sustituidas de Windows (DISM). Tarda
    /// varios minutos, así que sólo si el usuario lo pide.
    pub component_store: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dev_roots: Vec::new(),
            exclusions: Vec::new(),
            default_mode: None,
            language: None,
            theme: None,
            always_admin: false,
            tray: true,
            autostart: false,
            background: Background::default(),
            allow_system: false,
            onboarded: false,
            deletion_log: DELETION_LOG_DEFAULT,
            privacy: false,
            check_updates: true,
            component_store: false,
        }
    }
}

/// Análisis periódico en segundo plano: si lo que se puede limpiar supera el
/// umbral, avisa con una notificación de Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub enabled: bool,
    /// Horas entre análisis (1–168).
    pub every_hours: u32,
    /// Avisar a partir de estos MB limpiables.
    pub threshold_mb: u64,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            enabled: false,
            every_hours: 6,
            threshold_mb: 1024,
        }
    }
}

impl Settings {
    /// Lee los ajustes; si el archivo no existe devuelve los valores por defecto.
    pub fn load(path: &Path) -> Result<Self> {
        read_json(path).map(Option::unwrap_or_default)
    }

    /// Guarda los ajustes y una copia igual al lado (ver [`Settings::recover`]).
    pub fn save(&self, path: &Path) -> Result<()> {
        write_json(path, self)?;
        // La copia es un extra: si falla, lo principal ya está guardado.
        let _ = write_json(&backup_of(path), self);
        Ok(())
    }

    /// Lee los ajustes aunque el archivo esté dañado.
    ///
    /// Volver a los valores por defecto sin decir nada perdería las
    /// **exclusiones** y se limpiaría lo que el usuario pidió conservar. Por eso
    /// se prueba con la copia y se informa de lo que pasó. El archivo dañado se
    /// conserva como `settings.damaged.json`.
    pub fn recover(path: &Path) -> (Self, Recovery) {
        let error = match Self::load(path) {
            Ok(s) => return (s, Recovery::NotNeeded),
            Err(e) => e.to_string(),
        };
        let _ = std::fs::copy(path, path.with_file_name("settings.damaged.json"));
        match read_json(&backup_of(path)) {
            Ok(Some(s)) => {
                let s: Self = s;
                let _ = s.save(path);
                (s, Recovery::FromBackup)
            }
            _ => (Self::default(), Recovery::Lost(error)),
        }
    }
}

/// Qué hizo falta para leer los ajustes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recovery {
    NotNeeded,
    /// Estaban dañados; se usó la copia.
    FromBackup,
    /// Dañados y sin copia: valores por defecto, **sin exclusiones**.
    Lost(String),
}

impl Recovery {
    /// Aviso para el usuario, si hay algo que contar.
    pub fn notice(&self) -> Option<String> {
        match self {
            Self::NotNeeded => None,
            Self::FromBackup => Some(t("core.settings_restored")),
            Self::Lost(e) => Some(tf("core.settings_lost", &[("error", e)])),
        }
    }
}

fn backup_of(path: &Path) -> PathBuf {
    path.with_extension("bak")
}

/// Resumen de una limpieza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Segundos desde 1970 (UTC).
    pub timestamp: u64,
    pub mode: Option<String>,
    pub freed_bytes: u64,
    pub findings: usize,
    pub skipped_items: u64,
}

impl HistoryEntry {
    pub fn now(
        mode: Option<String>,
        freed_bytes: u64,
        findings: usize,
        skipped_items: u64,
    ) -> Self {
        Self {
            timestamp: unix_now(),
            mode,
            freed_bytes,
            findings,
            skipped_items,
        }
    }
}

/// Historial (más reciente al final). Archivo ausente o dañado = vacío.
pub fn load_history(path: &Path) -> Vec<HistoryEntry> {
    read_json(path).ok().flatten().unwrap_or_default()
}

pub fn append_history(path: &Path, entry: HistoryEntry) -> Result<()> {
    let mut all = load_history(path);
    all.push(entry);
    let excess = all.len().saturating_sub(HISTORY_MAX);
    all.drain(..excess);
    write_json(path, &all)
}

/// Algo que se eliminó (o se mandó a la papelera).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletionRecord {
    /// Segundos desde 1970 (UTC).
    pub timestamp: u64,
    /// `clean`, `space` o `dupes`.
    pub source: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// `true` = borrado definitivo; `false` = a la papelera.
    pub permanent: bool,
}

/// Añade registros al final de `deleted.log` (una línea JSON cada uno) y
/// deja como mucho los `keep` más recientes. `keep == 0`: no se guarda nada.
pub fn append_deletions(path: &Path, records: &[DeletionRecord], keep: u32) -> Result<()> {
    if records.is_empty() || keep == 0 {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let mut out = Vec::new();
    for r in records {
        serde_json::to_writer(&mut out, r).map_err(|e| Error::Config(e.to_string()))?;
        out.push(b'\n');
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Error::io(path, e))?;
    file.write_all(&out).map_err(|e| Error::io(path, e))?;
    drop(file);

    // Cada línea ocupa bastante más de 64 bytes: por debajo de eso no puede
    // haber más de `keep` líneas y no hace falta contarlas.
    if std::fs::metadata(path).is_ok_and(|m| m.len() > u64::from(keep) * 64) {
        trim_deletions(path, keep)?;
    }
    Ok(())
}

/// Registros guardados en `deleted.log`.
pub fn count_deletions(path: &Path) -> usize {
    std::fs::read_to_string(path).map_or(0, |t| t.lines().filter(|l| !l.trim().is_empty()).count())
}

/// Deja sólo los `keep` registros más recientes (`0` = borra el archivo).
/// Devuelve cuántos se quitaron.
pub fn trim_deletions(path: &Path, keep: u32) -> Result<usize> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(Error::io(path, e)),
    };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let removed = lines.len().saturating_sub(keep as usize);
    if removed == 0 {
        return Ok(0);
    }
    if keep == 0 {
        std::fs::remove_file(path).map_err(|e| Error::io(path, e))?;
        return Ok(removed);
    }
    let tmp = path.with_extension("log.tmp");
    std::fs::write(&tmp, lines[removed..].join("\n") + "\n").map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))?;
    Ok(removed)
}

/// Los últimos `limit` registros, el más reciente primero. Las líneas
/// dañadas se ignoran; sin archivo, vacío.
pub fn load_deletions(path: &Path, limit: usize) -> Vec<DeletionRecord> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str(l).ok())
        .take(limit)
        .collect()
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| Error::Config(format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Escritura atómica: archivo temporal, volcado a disco y renombrado. Sin el
/// volcado, un corte de luz puede dejar el archivo final lleno de ceros.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(|e| Error::Config(e.to_string()))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(&json)?;
            f.sync_all()
        })
        .map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(r"RCleaner\settings.json");
        assert_eq!(Settings::load(&file).unwrap(), Settings::default());

        let s = Settings {
            dev_roots: vec![PathBuf::from(r"D:\code")],
            exclusions: vec![PathBuf::from(r"C:\keep")],
            default_mode: Some("programador".into()),
            language: Some("en".into()),
            theme: None,
            always_admin: true,
            background: Background {
                enabled: true,
                ..Background::default()
            },
            ..Settings::default()
        };
        s.save(&file).unwrap();
        assert_eq!(Settings::load(&file).unwrap(), s);
    }

    #[test]
    fn corrupt_settings_is_error_history_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.json");
        std::fs::write(&f, "{no json").unwrap();
        assert!(Settings::load(&f).is_err());
        assert!(load_history(&f).is_empty());
    }

    #[test]
    fn damaged_settings_come_back_from_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("settings.json");
        assert_eq!(
            Settings::recover(&f),
            (Settings::default(), Recovery::NotNeeded)
        );
        let s = Settings {
            exclusions: vec![PathBuf::from(r"C:\keep")],
            ..Settings::default()
        };
        s.save(&f).unwrap();
        std::fs::write(&f, [0u8; 64]).unwrap();
        assert_eq!(Settings::recover(&f), (s, Recovery::FromBackup));
        assert!(dir.path().join("settings.damaged.json").exists());
        assert_eq!(Settings::recover(&f).1, Recovery::NotNeeded, "reparado");
        std::fs::write(&f, "{").unwrap();

        std::fs::remove_file(dir.path().join("settings.bak")).unwrap();
        let (s, r) = Settings::recover(&f);
        assert!(s.exclusions.is_empty());
        assert!(matches!(r, Recovery::Lost(_)) && r.notice().is_some());
    }

    #[test]
    fn history_is_capped() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("history.json");
        for i in 0..(HISTORY_MAX + 5) {
            append_history(&f, HistoryEntry::now(None, i as u64, 1, 0)).unwrap();
        }
        let h = load_history(&f);
        assert_eq!(h.len(), HISTORY_MAX);
        assert_eq!(h.last().unwrap().freed_bytes, (HISTORY_MAX + 4) as u64);
    }

    #[test]
    fn old_settings_get_new_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("settings.json");
        std::fs::write(&f, r#"{"theme":"dark"}"#).unwrap();
        let s = Settings::load(&f).unwrap();
        assert_eq!(s.theme.as_deref(), Some("dark"));
        assert!(s.tray);
        assert!(!s.allow_system);
        assert_eq!(s.background.every_hours, 6);
    }

    #[test]
    fn deletions_log_appends_and_reads_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join(r"RCleaner\deleted.log");
        assert!(load_deletions(&f, 10).is_empty());
        let rec = |n: u64| DeletionRecord {
            timestamp: n,
            source: "space".into(),
            path: PathBuf::from(format!(r"C:\x\{n}")),
            bytes: n,
            permanent: false,
        };
        append_deletions(&f, &[rec(1), rec(2)], 100).unwrap();
        append_deletions(&f, &[rec(3)], 100).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(&f)
            .unwrap()
            .write_all(b"{broken\n")
            .unwrap();
        let got = load_deletions(&f, 2);
        assert_eq!(got, vec![rec(3), rec(2)]);
    }

    #[test]
    fn deletions_log_respects_limit_and_can_be_cleared() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("deleted.log");
        let rec = |n: u64| DeletionRecord {
            timestamp: n,
            source: "space".into(),
            path: PathBuf::from(format!("C:\\x\\{n}")),
            bytes: n,
            permanent: false,
        };
        append_deletions(&f, &[rec(1)], 0).unwrap();
        assert!(!f.exists(), "0 = no guardar");
        let many: Vec<_> = (1..=5).map(rec).collect();
        append_deletions(&f, &many, 100).unwrap();
        assert_eq!(count_deletions(&f), 5);
        assert_eq!(trim_deletions(&f, 2).unwrap(), 3);
        let left = load_deletions(&f, 10);
        assert_eq!(left.iter().map(|r| r.timestamp).collect::<Vec<_>>(), [5, 4]);
        assert_eq!(trim_deletions(&f, 0).unwrap(), 2);
        assert!(!f.exists());
        assert_eq!(trim_deletions(&f, 0).unwrap(), 0);
    }
}
