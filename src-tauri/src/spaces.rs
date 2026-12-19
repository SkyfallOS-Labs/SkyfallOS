//! Borderless app windows share the global logical coordinate system used
//! for captures. AppKit measures Y from the bottom of the primary display.
use objc2_app_kit::{NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior as Behavior};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;

fn frame(primary_height: f64, x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(x, primary_height - y - height),
        NSSize::new(width, height),
    )
}

pub fn place(
    window: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let owned = window.clone();
    let update = move || {
        let ptr = owned.ns_window().map_err(|e| e.to_string())?;
        // The webview owns this NSWindow for the duration of this main-thread call.
        let native = unsafe { &*ptr.cast::<NSWindow>() };
        let primary = core_graphics::display::CGDisplay::main().bounds();
        let rect = frame(primary.size.height, x, y, width, height);
        // Joining ordinary Spaces alone doesn't include other apps' full-screen Spaces.
        let behavior = Behavior::CanJoinAllSpaces
            | Behavior::FullScreenAuxiliary
            | Behavior::CanJoinAllApplications
            | Behavior::IgnoresCycle;
        if native.collectionBehavior() != behavior {
            native.setCollectionBehavior(behavior);
        }
        let level = NSStatusWindowLevel + isize::from(owned.label() == "main");
        if native.level() != level {
            native.setLevel(level);
        }
        if native.frame() != rect {
            native.setFrame_display(rect, true);
        }
        Ok(())
    };
    if objc2::MainThreadMarker::new().is_some() {
        return update();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(update());
        })
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|_| "A janela foi fechada.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_uses_logical_points_for_offset_displays() {
        assert_eq!(
            frame(900., 0., 0., 1440., 900.).origin,
            NSPoint::new(0., 0.)
        );
        assert_eq!(
            frame(900., -1920., -180., 1920., 1080.).origin,
            NSPoint::new(-1920., 0.)
        );
        assert_eq!(
            frame(900., 120., -1080., 1920., 1080.).origin,
            NSPoint::new(120., 900.)
        );
        assert_eq!(
            frame(900., 140., 900., 1280., 720.).origin,
            NSPoint::new(140., -720.)
        );
    }
}
