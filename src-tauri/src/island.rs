use crate::{capture, panel, stop};
use std::sync::Mutex;
use tauri::{
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
pub struct Island {
    pub anchor: Mutex<Option<(f64, f64)>>,
    shortcuts: Mutex<Option<[Shortcut; 2]>>,
}

fn toggle(app: &AppHandle) {
    let Some(bar) = app.get_webview_window("main") else {
        return;
    };
    if bar.is_visible().unwrap_or(false) {
        stop(app);
        let _ = bar.hide();
    } else {
        let _ = app.emit_to("main", "reveal", ());
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    // Monochrome template for the menu bar, independent of the Dock artwork.
    let mut rgba = vec![0; 36 * 36 * 4];
    for y in 0..36 {
        for x in 0..36 {
            let dx = x as f64 - 12.;
            let dy = y as f64 - 23.;
            let star = dx.abs().sqrt() + dy.abs().sqrt() < 3.55;
            let trail = x > 12 && y < 20 && (dy + dx + 4. - (dx * 0.29).sin() * 2.).abs() < 2.;
            if star || trail {
                rgba[(y * 36 + x) * 4 + 3] = 255;
            }
        }
    }
    let menu = tauri::menu::MenuBuilder::new(app)
        .text("toggle", "Mostrar ou ocultar a ilha")
        .text("stop", "Parar")
        .separator()
        .text("quit", "Encerrar Skyfall")
        .build()?;
    TrayIconBuilder::with_id("skyfall")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" => toggle(app),
            "stop" => stop(app),
            "quit" => app.exit(0),
            _ => (),
        })
        .icon_templated(tauri::image::Image::new_owned(rgba, 36, 36))
        .tooltip("Skyfall")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[tauri::command]
pub fn login_item(
    window: WebviewWindow,
    enabled: Option<bool>,
    initial: bool,
) -> Result<bool, String> {
    panel(&window)?;
    let login = window.autolaunch();
    let installed = std::env::current_exe().is_ok_and(|p| {
        p.components()
            .any(|part| part.as_os_str() == "Applications")
    });
    let enabled =
        enabled.or_else(|| (initial && installed && !cfg!(debug_assertions)).then_some(true));
    let current = login.is_enabled().map_err(|e| e.to_string())?;
    if let Some(enable) = enabled.filter(|v| *v != current) {
        if enable {
            login.enable()
        } else {
            login.disable()
        }
        .map_err(|e| e.to_string())?;
    }
    login.is_enabled().map_err(|e| e.to_string())
}

fn parse_keys(show: &str, halt: &str) -> Result<[Shortcut; 2], String> {
    let parse = |s: &str| {
        s.parse::<Shortcut>()
            .ok()
            .filter(|k| {
                k.mods
                    .intersects(Modifiers::SUPER | Modifiers::ALT | Modifiers::CONTROL)
            })
            .ok_or("Use ⌘, ⌥ ou ⌃ junto com uma tecla.")
    };
    let keys = [parse(show)?, parse(halt)?];
    if keys[0] == keys[1] {
        return Err("Escolha dois atalhos diferentes.".into());
    }
    Ok(keys)
}

#[tauri::command]
pub fn shortcuts(window: WebviewWindow, show: String, halt: String) -> Result<(), String> {
    panel(&window)?;
    let keys = parse_keys(&show, &halt)?;
    let state = window.state::<Island>();
    let mut active = state.shortcuts.lock().unwrap();
    let old = active.as_slice();
    let manager = window.global_shortcut();
    let mut added = Vec::new();
    for key in keys {
        if old.iter().any(|pair| pair.contains(&key)) {
            continue;
        }
        if manager
            .on_shortcut(key, |app, key, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                let current = *app.state::<Island>().shortcuts.lock().unwrap();
                if let Some([show, halt]) = current {
                    if key == &halt {
                        stop(app)
                    }
                    if key == &show {
                        toggle(app)
                    }
                }
            })
            .is_err()
        {
            for registered in added {
                let _ = manager.unregister(registered);
            }
            return Err(format!(
                "Atalho indisponível: {key}. Tente outra combinação."
            ));
        }
        added.push(key);
    }
    for key in old.iter().flatten().filter(|k| !keys.contains(k)) {
        let _ = manager.unregister(*key);
    }
    *active = Some(keys);
    Ok(())
}

pub fn fit(
    screens: &[capture::Target],
    anchor: Option<(f64, f64)>,
    expanded: bool,
    top: f64,
) -> Option<(f64, f64, f64, f64)> {
    let primary = screens.first()?;
    let (x, y, screen) = anchor
        .and_then(|(x, y)| {
            screens
                .iter()
                .find(|s| {
                    (s.x..s.x + s.width).contains(&(x + 86.))
                        && (s.y..s.y + s.height).contains(&(y + 23.))
                })
                .map(|s| (x, y, s))
        })
        .unwrap_or((primary.x + (primary.width - 172.) / 2., top, primary));
    let w = if expanded { 420. } else { 172. };
    let h = if expanded {
        590_f64.min(screen.height - 80.)
    } else {
        46.
    };
    let min_y = if screen.id == primary.id {
        top
    } else {
        screen.y + 28.
    };
    Some((
        (x + 86. - w / 2.).clamp(screen.x, (screen.x + screen.width - w).max(screen.x)),
        y.clamp(min_y, (screen.y + screen.height - h - 6.).max(min_y)),
        w,
        h,
    ))
}

#[tauri::command]
pub fn anchor(window: WebviewWindow, point: Option<(f64, f64)>) -> Result<(), String> {
    panel(&window)?;
    *window.state::<Island>().anchor.lock().unwrap() = point;
    crate::resize(&window, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_require_distinct_modified_keys() {
        assert!(parse_keys("Command+Shift+Space", "Command+Shift+K").is_ok());
        assert!(parse_keys("K", "Command+Shift+K").is_err());
        assert!(parse_keys("Command+K", "Command+K").is_err());
    }
    #[test]
    fn drawer_fits_and_unplugged_display_falls_back() {
        let main = capture::Target {
            id: 1,
            pid: 0,
            x: 0.,
            y: 0.,
            width: 1400.,
            height: 900.,
        };
        let left = capture::Target {
            id: 2,
            x: -1400.,
            ..main.clone()
        };
        let pos = Some((-220., 830.));
        assert_eq!(
            fit(&[main.clone(), left], pos, true, 30.),
            Some((-420., 304., 420., 590.))
        );
        assert_eq!(fit(&[main], pos, false, 30.), Some((614., 30., 172., 46.)));
    }
}
