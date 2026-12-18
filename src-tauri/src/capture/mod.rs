#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Target {
    pub id: u32,
    pub pid: i32,

    // ScreenCaptureKit uses logical points with a top-left origin.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(any(target_os = "macos", test))]
pub fn image_size(width: f64, height: f64) -> (u32, u32) {
    // ~1.2k image tokens for a 16:9 screen; still legible for code and web text.
    let scale = (1366.0 / width.max(height)).min(1.0);
    let pixels = |points: f64| (points * scale).round().max(1.0) as u32;
    (pixels(width), pixels(height))
}

#[cfg(target_os = "macos")]
pub use mac::{aligned, allowed, front, grab, pick, screens, Selection};

#[cfg(target_os = "macos")]
mod mac {
    use super::{image_size, Target};
    use jpeg_encoder::{ColorType, Encoder};
    use screencapturekit::{
        prelude::*,
        screenshot_manager::{CGImageExt, SCScreenshotManager},
    };

    use core_graphics::display::CGDisplay;

    pub fn screens() -> Result<Vec<Target>, String> {
        let ids = CGDisplay::active_displays().map_err(|_| "Falha ao consultar os monitores.")?;
        let mut displays: Vec<_> = ids
            .into_iter()
            .map(|id| {
                let frame = CGDisplay::new(id).bounds();
                Target {
                    id,
                    pid: 0,
                    x: frame.origin.x,
                    y: frame.origin.y,
                    width: frame.size.width,
                    height: frame.size.height,
                }
            })
            .collect();
        displays.sort_by_key(|t| t.id != CGDisplay::main().id);
        Ok(displays)
    }

    pub fn aligned(target: &Target) -> bool {
        let display = CGDisplay::new(target.id);
        let bounds = display.bounds();
        display.is_active()
            && bounds.origin.x == target.x
            && bounds.origin.y == target.y
            && bounds.size.width == target.width
            && bounds.size.height == target.height
    }
    #[derive(Clone)]
    pub struct Selection {
        pub id: u32,
        filter: std::sync::Arc<SCContentFilter>,
    }

    pub async fn pick(app: tauri::AppHandle) -> Result<Selection, String> {
        use screencapturekit::content_sharing_picker::*;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let Ok(mut config) = SCContentSharingPickerConfiguration::new() else {
                let _ = tx.send(Err("Seletor indisponível.".into()));
                return;
            };
            config.set_allowed_picker_modes(&[SCContentSharingPickerMode::SingleDisplay]);
            config.set_allows_changing_selected_content(false);
            let _ = config.set_excluded_bundle_ids(&["dev.skyfall.desktop"]);
            SCContentSharingPicker::show(&config, move |outcome| {
                let selected = match outcome {
                    SCPickerOutcome::Picked(result) => result
                        .displays()
                        .first()
                        .map(|d| Selection {
                            id: d.display_id(),
                            filter: std::sync::Arc::new(result.filter()),
                        })
                        .ok_or_else(|| "Selecione um monitor inteiro.".to_string()),
                    SCPickerOutcome::Cancelled => Err("Seleção cancelada.".into()),
                    SCPickerOutcome::Error(_) => {
                        Err("Não foi possível compartilhar o monitor.".into())
                    }
                };
                let _ = tx.send(selected);
            });
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|_| "O seletor foi fechado.")?
    }

    /// Front-most window owner on the display, without Screen Recording access.
    pub fn front(target: &Target) -> (i32, String) {
        use core_foundation::{
            base::{CFType, TCFType},
            dictionary::{CFDictionary, CFDictionaryRef},
            number::CFNumber,
            string::CFString,
        };
        use core_graphics::{geometry::CGRect, window::*};
        let own = std::process::id() as i64;
        let Some(list) = copy_window_info(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            kCGNullWindowID,
        ) else {
            return (0, String::new());
        };
        for item in list.iter() {
            let info: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
            let value = |key: &'static str| {
                info.find(CFString::from_static_string(key))
                    .map(|v| v.clone())
            };
            let number = |key| {
                value(key)
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_i64())
            };
            if number("kCGWindowLayer") != Some(0) {
                continue;
            }
            let Some(pid) = number("kCGWindowOwnerPID").filter(|pid| *pid != own) else {
                continue;
            };
            let Some(rect) = value("kCGWindowBounds")
                .and_then(|v| v.downcast::<CFDictionary>())
                .and_then(|d| CGRect::from_dict_representation(&d))
            else {
                continue;
            };
            if rect.size.width < 40. || rect.size.height < 40. {
                continue;
            }
            let x = rect.origin.x + rect.size.width / 2.;
            let y = rect.origin.y + rect.size.height / 2.;
            if !(target.x..target.x + target.width).contains(&x)
                || !(target.y..target.y + target.height).contains(&y)
            {
                continue;
            }
            let name = value("kCGWindowOwnerName")
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string())
                .unwrap_or_default();
            return (pid as i32, name);
        }
        (0, String::new())
    }

    pub fn allowed() -> bool {
        core_graphics::access::ScreenCaptureAccess.preflight()
    }

    pub fn grab(id: u32, selection: Option<Selection>) -> Result<(Target, Vec<u8>), String> {
        if let Some(picked) = selection.filter(|s| s.id == id) {
            let mut screen = screens()?
                .into_iter()
                .find(|s| s.id == id)
                .ok_or("Monitor desconectado.")?;
            screen.pid = front(&screen).0;
            return screenshot(screen, &picked.filter);
        }
        if !allowed() {
            return Err("Sem permissão de Gravação de Tela.".into());
        }
        let content = SCShareableContent::create()
            .with_on_screen_windows_only(true)
            .get()
            .map_err(|_|"O macOS não disponibilizou a tela. Nos ajustes do Skyfall, clique em Compartilhar monitor e escolha a tela.".to_string())?;
        let display = content
            .displays()
            .into_iter()
            .find(|d| d.display_id() == id)
            .ok_or("Monitor indisponível.")?;
        let frame = display.frame();
        let own = std::process::id() as i32;
        let mut selected = Target {
            id,
            pid: 0,
            x: frame.origin.x,
            y: frame.origin.y,
            width: frame.size.width,
            height: frame.size.height,
        };

        selected.pid = front(&selected).0;
        // Hide Skyfall's own bar and overlay; fall back to its windows, then to nothing.
        let apps = content.applications();
        let windows = content.windows();
        let own_apps: Vec<_> = apps.iter().filter(|a| a.process_id() == own).collect();
        let own_windows: Vec<_> = windows
            .iter()
            .filter(|w| {
                w.owning_application()
                    .is_some_and(|a| a.process_id() == own)
            })
            .collect();
        let builder = SCContentFilter::create().with_display(&display);
        let builder = if !own_apps.is_empty() {
            builder.with_excluding_applications(&own_apps, &[])
        } else {
            builder.with_excluding_windows(&own_windows)
        };
        let filter = builder
            .build()
            .map_err(|_| "Falha ao selecionar o monitor.")?;
        screenshot(selected, &filter)
    }

    fn screenshot(selected: Target, filter: &SCContentFilter) -> Result<(Target, Vec<u8>), String> {
        let (width, height) = image_size(selected.width, selected.height);
        let config = SCStreamConfiguration::new()
            .with_width(width)
            .with_height(height)
            .with_shows_cursor(false);
        let image = SCScreenshotManager::capture_image(filter, &config)
            .map_err(|e| format!("Falha ao capturar o monitor: {e}"))?;
        if image.width() as u32 != width || image.height() as u32 != height {
            return Err("A captura tem dimensões inesperadas.".into());
        }
        let rgba = image.rgba_data().map_err(|_| "Falha ao ler a imagem.")?;
        let mut jpeg = Vec::new();
        Encoder::new(&mut jpeg, 82)
            .encode(&rgba, width as u16, height as u16, ColorType::Rgba)
            .map_err(|_| "Falha ao comprimir a imagem.")?;
        Ok((selected, jpeg))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn aligned(_: &Target) -> bool {
    false
}
#[cfg(not(target_os = "macos"))]
pub fn screens() -> Result<Vec<Target>, String> {
    Err("Requer macOS.".into())
}
#[cfg(not(target_os = "macos"))]
#[derive(Clone)]
pub struct Selection {
    pub id: u32,
}
#[cfg(not(target_os = "macos"))]
pub async fn pick(_: tauri::AppHandle) -> Result<Selection, String> {
    Err("Requer macOS.".into())
}
#[cfg(not(target_os = "macos"))]
pub fn front(_: &Target) -> (i32, String) {
    (0, String::new())
}
#[cfg(not(target_os = "macos"))]
pub fn allowed() -> bool {
    false
}
#[cfg(not(target_os = "macos"))]
pub fn grab(_: u32, _: Option<Selection>) -> Result<(Target, Vec<u8>), String> {
    Err("A captura requer macOS 14 ou posterior.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_preserves_aspect_ratio_without_upscaling() {
        assert_eq!(image_size(1920., 1080.), (1366, 768));
        assert_eq!(image_size(1080., 1920.), (768, 1366));
        assert_eq!(image_size(640., 480.), (640, 480));
    }
}
