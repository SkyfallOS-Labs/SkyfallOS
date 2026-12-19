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
impl Target {
    /// Quartz and Accessibility report global points. A spanning window can
    /// fill the selected display while its center lies on the next one.
    pub fn contains_window(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let overlap_x = (x + w).min(self.x + self.width) - x.max(self.x);
        let overlap_y = (y + h).min(self.y + self.height) - y.max(self.y);
        if overlap_x <= 0. || overlap_y <= 0. {
            return false;
        }
        ((self.x..self.x + self.width).contains(&(x + w / 2.))
            && (self.y..self.y + self.height).contains(&(y + h / 2.)))
            || overlap_x * overlap_y >= self.width * self.height * 0.8
    }
}

#[cfg(any(target_os = "macos", test))]
pub fn image_size(width: f64, height: f64) -> (u32, u32) {
    // ~1.2k image tokens for a 16:9 screen; still legible for code and web text.
    let scale = (1366.0 / width.max(height)).min(1.0);
    let pixels = |points: f64| (points * scale).round().max(1.0) as u32;
    (pixels(width), pixels(height))
}

#[cfg(target_os = "macos")]
pub use mac::{aligned, allowed, frame, front, front_identity, pick, screens, Selection};

#[cfg(target_os = "macos")]
mod mac {
    use super::{image_size, Target};
    use crate::vision::Frame;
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
        let handle = app.clone();
        app.run_on_main_thread(move || {
            use tauri::Manager;
            let ids: Vec<_> = handle
                .webview_windows()
                .values()
                .filter_map(|w| {
                    let ptr = w.ns_window().ok()?;
                    // Tauri owns each window while we read its number on the main thread.
                    let native = unsafe { &*ptr.cast::<objc2_app_kit::NSWindow>() };
                    u32::try_from(native.windowNumber()).ok()
                })
                .collect();
            let Ok(mut config) = SCContentSharingPickerConfiguration::new() else {
                let _ = tx.send(Err("Seletor indisponível.".into()));
                return;
            };
            config.set_allowed_picker_modes(&[SCContentSharingPickerMode::SingleDisplay]);
            config.set_allows_changing_selected_content(false);
            config.set_excluded_window_ids(&ids);
            let _ = config.set_excluded_bundle_ids(&[&handle.config().identifier]);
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
        let (pid, name, _) = front_identity(target);
        (pid, name)
    }

    pub fn front_identity(target: &Target) -> (i32, String, i64) {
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
            return (0, String::new(), 0);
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
            let Some(layer) = number("kCGWindowLayer").filter(|layer| *layer >= 0) else {
                continue;
            };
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
            if !target.contains_window(
                rect.origin.x,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
            ) {
                continue;
            }
            // Full-screen renderers can use an elevated window. Ignore
            // floating palettes and system overlays owned by other apps.
            if layer != 0
                && !(rect.origin.x <= target.x + 1.
                    && rect.origin.y <= target.y + 1.
                    && rect.origin.x + rect.size.width >= target.x + target.width - 1.
                    && rect.origin.y + rect.size.height >= target.y + target.height - 1.
                    && objc2_app_kit::NSWorkspace::sharedWorkspace()
                        .frontmostApplication()
                        .is_some_and(|app| i64::from(app.processIdentifier()) == pid))
            {
                continue;
            }
            let name = value("kCGWindowOwnerName")
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string())
                .unwrap_or_default();
            return (
                pid as i32,
                name,
                number("kCGWindowNumber").unwrap_or_default(),
            );
        }
        (0, String::new(), 0)
    }

    pub fn allowed() -> bool {
        core_graphics::access::ScreenCaptureAccess.preflight()
    }

    pub fn frame(id: u32, selection: Option<Selection>) -> Result<(Target, Frame), String> {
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

    fn screenshot(selected: Target, filter: &SCContentFilter) -> Result<(Target, Frame), String> {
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
        Ok((
            selected,
            Frame {
                width: width as usize,
                height: height as usize,
                rgba,
            },
        ))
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
pub fn front_identity(_: &Target) -> (i32, String, i64) {
    (0, String::new(), 0)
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
pub fn frame(_: u32, _: Option<Selection>) -> Result<(Target, crate::vision::Frame), String> {
    Err("A captura requer macOS 14 ou posterior.".into())
}

pub fn grab(id: u32, selection: Option<Selection>) -> Result<(Target, Vec<u8>), String> {
    let (target, frame) = frame(id, selection)?;
    Ok((target, frame.jpeg(None)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_windows_on_offset_and_spanning_displays() {
        let target = Target {
            id: 2,
            pid: 1,
            x: -1600.,
            y: -200.,
            width: 1600.,
            height: 900.,
        };
        assert!(target.contains_window(-1600., -200., 1600., 900.));
        assert!(target.contains_window(-1600., -200., 3600., 900.));
        assert!(target.contains_window(-800., 100., 300., 240.));
        assert!(!target.contains_window(0., 0., 1440., 900.));
        assert!(!target.contains_window(-5., 0., 1440., 900.));
        assert!(!target.contains_window(-1600., 700., 1600., 900.));
    }

    #[test]
    fn jpeg_preserves_aspect_ratio_without_upscaling() {
        assert_eq!(image_size(1920., 1080.), (1366, 768));
        assert_eq!(image_size(1080., 1920.), (768, 1366));
        assert_eq!(image_size(640., 480.), (640, 480));
    }
}
