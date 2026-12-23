//! Ventana principal y bandeja del sistema.
//!
//! Para que RCleaner ocupe lo mínimo cuando está en la bandeja, la ventana no
//! se oculta: se **destruye** (WebView2 y sus procesos se cierran) y se
//! liberan los análisis grandes. Al volver se crea de nuevo desde la
//! configuración de `tauri.conf.json`; el estado importante vive en Rust.

use crate::state::{AppState, lock};
use crp_core::t;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{
    AppHandle, Manager, Theme, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

const TRAY_ID: &str = "rcleaner";
const MAIN: &str = "main";

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", t("app.tray.open"), true, None::<&str>)?,
            &MenuItem::with_id(app, "check", t("app.tray.check"), true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", t("app.tray.quit"), true, None::<&str>)?,
        ],
    )
}

/// Icono de la bandeja con su menú. Siempre visible mientras la app corre.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("RCleaner")
        .menu(&menu(app)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show(app),
            "check" => crate::background::check_now(app.clone()),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Textos del menú en el idioma actual.
pub fn refresh_menu(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ID), menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn set_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}

/// Muestra la ventana principal (creándola si estaba en la bandeja).
pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        fit_to_screen(&w);
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == MAIN) else {
        return;
    };
    let theme = lock(&app.state::<AppState>().settings).theme.clone();
    // Oculta hasta colocarla: así no se la ve saltar de sitio.
    match WebviewWindowBuilder::from_config(app, cfg).and_then(|b| {
        b.visible(false)
            .theme(window_theme(theme.as_deref()))
            .build()
    }) {
        Ok(w) => {
            paint(&w);
            center(&w, cfg.width, cfg.height);
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("no se pudo abrir la ventana: {e}"),
    }
}

/// Tema elegido en Ajustes (`None` = el de Windows).
fn window_theme(theme: Option<&str>) -> Option<Theme> {
    match theme {
        Some("light") => Some(Theme::Light),
        Some("dark") => Some(Theme::Dark),
        _ => None,
    }
}

/// Fondo de la ventana del color del tema (`--bg` en app.css): sin un destello
/// negro al abrir o agrandar con el tema claro.
fn paint(w: &WebviewWindow) {
    let color = match w.theme() {
        Ok(Theme::Light) => Color(0xf5, 0xf6, 0xf8, 0xff),
        _ => Color(0x0b, 0x0c, 0x10, 0xff),
    };
    let _ = w.set_background_color(Some(color));
}

/// Aplica a la ventana abierta un cambio de tema en Ajustes.
pub fn apply_theme(app: &AppHandle, theme: Option<&str>) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.set_theme(window_theme(theme));
        paint(&w);
    }
}

/// Parte del área visible que ocupa como mucho la ventana al abrirse.
const MAX_SHARE: f64 = 0.92;

/// Coloca la ventana recién creada: siempre en el centro y con el tamaño de
/// diseño, o menos si no cabe. No se recuerda dónde estaba la última vez.
fn center(w: &WebviewWindow, width: f64, height: f64) {
    // El monitor donde está el ratón: es donde el usuario acaba de abrirla.
    let monitor = w
        .cursor_position()
        .ok()
        .and_then(|p| w.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(m) = monitor else {
        let _ = w.center();
        return;
    };
    let area = m.work_area();
    let (x, y, width, height) = centered(
        (width * m.scale_factor(), height * m.scale_factor()),
        (
            area.position.x,
            area.position.y,
            area.size.width as i32,
            area.size.height as i32,
        ),
    );
    // Primero la posición: al cambiar de monitor cambia la escala.
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    let _ = w.set_size(tauri::PhysicalSize::new(width as u32, height as u32));
    // Y otra vez sin contar el borde invisible, que la dejaba desviada.
    let (left, top) = frame(w);
    let _ = w.set_position(tauri::PhysicalPosition::new(x - left, y - top));
}

/// Borde invisible `(izquierda, arriba)` que Windows añade alrededor de la
/// ventana para poder cambiarle el tamaño.
fn frame(w: &WebviewWindow) -> (i32, i32) {
    match (w.outer_position(), w.inner_position()) {
        (Ok(outer), Ok(inner)) => (inner.x - outer.x, inner.y - outer.y),
        _ => (0, 0),
    }
}

/// Rectángulo `(x, y, ancho, alto)` centrado en `area` y sin pasar de
/// [`MAX_SHARE`].
fn centered(size: (f64, f64), area: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (ax, ay, aw, ah) = area;
    let width = size.0.min(f64::from(aw) * MAX_SHARE).round() as i32;
    let height = size.1.min(f64::from(ah) * MAX_SHARE).round() as i32;
    (ax + (aw - width) / 2, ay + (ah - height) / 2, width, height)
}

/// Mete la ventana en el área visible del monitor (sin la barra de tareas): si
/// cambió la resolución o se quitó un monitor pudo quedar fuera.
fn fit_to_screen(w: &WebviewWindow) {
    if w.is_maximized().unwrap_or(false) {
        return;
    }
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten());
    // Lo que se ve, sin el borde invisible: es lo que cambia `set_size`.
    let (Some(m), Ok(pos), Ok(size)) = (monitor, w.inner_position(), w.inner_size()) else {
        return;
    };
    let (x, y, width, height) = fit(
        (pos.x, pos.y, size.width as i32, size.height as i32),
        (
            m.work_area().position.x,
            m.work_area().position.y,
            m.work_area().size.width as i32,
            m.work_area().size.height as i32,
        ),
    );
    if (width, height) != (size.width as i32, size.height as i32) {
        let _ = w.set_size(tauri::PhysicalSize::new(width as u32, height as u32));
    }
    if (x, y) != (pos.x, pos.y) {
        let (left, top) = frame(w);
        let _ = w.set_position(tauri::PhysicalPosition::new(x - left, y - top));
    }
}

/// Rectángulo `(x, y, ancho, alto)` metido dentro de `area`.
fn fit(win: (i32, i32, i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (ax, ay, aw, ah) = area;
    let width = win.2.min(aw);
    let height = win.3.min(ah);
    let x = win.0.clamp(ax, ax + aw - width);
    let y = win.1.clamp(ay, ay + ah - height);
    (x, y, width, height)
}

/// Cierra la ventana y deja la app en la bandeja con la mínima memoria. Si
/// hay una tarea en curso, sólo la oculta (para no perder su resultado).
pub fn hide(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(w) = app.get_webview_window(MAIN) else {
        return;
    };
    if state.is_busy() {
        let _ = w.hide();
        return;
    }
    state.to_tray.store(true, Ordering::SeqCst);
    let _ = w.destroy();
}

/// Tras cerrar la ventana: soltar análisis grandes y devolver memoria.
fn release(app: &AppHandle) {
    app.state::<AppState>().drop_heavy();
    std::thread::spawn(|| {
        // WebView2 tarda un poco en cerrar sus procesos.
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(800));
            crp_platform::process::trim_memory();
        }
    });
}

/// Minimizar con "bandeja" activado → a la bandeja.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN {
        return;
    }
    let app = window.app_handle().clone();
    match event {
        WindowEvent::Resized(_) => {
            let tray = lock(&app.state::<AppState>().settings).tray;
            if tray && window.is_minimized().unwrap_or(false) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || hide(&handle));
            }
        }
        // Cerrar a mitad de un borrado lo dejaría a medias: preguntar.
        WindowEvent::CloseRequested { api, .. } if app.state::<AppState>().is_deleting() => {
            api.prevent_close();
            quit(&app);
        }
        // Windows cambió entre claro y oscuro.
        WindowEvent::ThemeChanged(_) => {
            if let Some(w) = app.get_webview_window(MAIN) {
                paint(&w);
            }
        }
        WindowEvent::Destroyed => release(&app),
        _ => {}
    }
}

/// Sale de RCleaner. Si está borrando algo, pregunta antes; si el usuario
/// insiste, detiene el borrado y sale cuando acaba el archivo en curso.
pub fn quit(app: &AppHandle) {
    if !app.state::<AppState>().is_deleting() {
        app.exit(0);
        return;
    }
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    app.dialog()
        .message(t("app.quit.body"))
        .title("RCleaner")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            t("app.quit.stop"),
            t("app.quit.keep"),
        ))
        .show(move |leave| {
            ASKING.store(false, Ordering::SeqCst);
            if !leave {
                return;
            }
            let state = handle.state::<AppState>();
            state.cancel_deletions();
            for _ in 0..100 {
                if !state.is_deleting() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            handle.exit(0);
        });
}

/// Al cerrarse la última ventana: seguir en la bandeja si se pidió (o si el
/// análisis en segundo plano está activo); si no, salir.
pub fn keep_running(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let to_tray = state.to_tray.swap(false, Ordering::SeqCst);
    to_tray || lock(&state.settings).background.enabled
}

#[cfg(test)]
mod tests {
    use super::{centered, fit};

    #[test]
    fn opens_centered_and_never_larger_than_the_screen() {
        // Pantalla grande: tamaño de diseño, centrada.
        assert_eq!(
            centered((1240.0, 800.0), (0, 0, 1920, 1040)),
            (340, 120, 1240, 800)
        );
        // Portátil pequeño: deja margen.
        assert_eq!(
            centered((1240.0, 800.0), (0, 0, 1280, 680)),
            (51, 27, 1178, 626)
        );
        // Segundo monitor a la izquierda.
        assert_eq!(
            centered((1000.0, 500.0), (-1920, 100, 1920, 1000)),
            (-1460, 350, 1000, 500)
        );
    }

    #[test]
    fn keeps_the_window_inside_the_work_area() {
        let area = (0, 0, 1536, 816);
        // Cabe: no cambia.
        assert_eq!(fit((100, 50, 1240, 700), area), (100, 50, 1240, 700));
        // Se sale por abajo: sube.
        assert_eq!(fit((22, 67, 1254, 808), area), (22, 8, 1254, 808));
        // Más alta que la pantalla: se ajusta al alto disponible.
        assert_eq!(fit((0, -20, 1240, 900), area), (0, 0, 1240, 816));
        // Fuera por la izquierda (otro monitor que ya no está).
        assert_eq!(fit((-2000, 100, 1240, 700), area), (0, 100, 1240, 700));
    }
}
