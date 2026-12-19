use crate::{capture::Target, provider::Action};

#[cfg(target_os = "macos")]
pub use mac::{bring, execute, focus, read_document, window};

#[cfg(not(target_os = "macos"))]
pub fn window(_: &Target) -> Option<String> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn bring(_: &Target) -> Option<String> {
    None
}

/// `file:///Users/me/a%20b.py` -> `/Users/me/a b.py`.
fn file_path(url: &str) -> String {
    let raw = url.strip_prefix("file://").unwrap_or(url).as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let hex = raw
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                i += 3;
            }
            (byte, _) => {
                bytes.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&bytes)
        .trim_end_matches('/')
        .to_string()
}

#[cfg(test)]
#[test]
fn document_urls_become_paths() {
    assert_eq!(
        file_path("file:///Users/me/jogo%20novo.py"),
        "/Users/me/jogo novo.py"
    );
    assert_eq!(file_path("file:///Users/me/"), "/Users/me");
}

#[cfg(not(target_os = "macos"))]
pub fn read_document(_: &Target, _: impl Fn() -> bool) -> Result<String, String> {
    Err("Requer macOS.".into())
}

#[cfg(not(target_os = "macos"))]
pub fn focus() -> serde_json::Value {
    serde_json::Value::Null
}

#[cfg(not(target_os = "macos"))]
pub fn execute(_: &Target, _: &Action, _: impl Fn() -> bool) -> Result<(), String> {
    Err("A interação com janelas requer macOS.".into())
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use accessibility_sys::*;
    use core_foundation::{
        base::{CFType, TCFType},
        string::CFString,
    };
    use core_graphics::{
        event::{
            CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, EventField,
            KeyCode,
        },
        event_source::{CGEventSource, CGEventSourceStateID},
        geometry::CGPoint,
    };
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    use std::{
        io::Write,
        process::{Command, Stdio},
        ptr, thread,
        time::Duration,
    };

    const FOCUS: &str = "Coloque o aplicativo desejado em primeiro plano e tente novamente.";
    const CHANGED: &str = "O monitor mudou. Repita o comando.";
    const EVENT: &str = "Falha ao criar o evento de entrada.";

    struct Element(CFType);

    impl Element {
        // All callers transfer a +1 reference from an AX Create/Copy function.
        unsafe fn owned(raw: AXUIElementRef) -> Result<Self, String> {
            if raw.is_null() {
                return Err(FOCUS.into());
            }
            let value = unsafe { CFType::wrap_under_create_rule(raw.cast()) };
            if value.type_of() != unsafe { AXUIElementGetTypeID() } {
                return Err(FOCUS.into());
            }
            Ok(Self(value))
        }

        fn raw(&self) -> AXUIElementRef {
            self.0.as_CFTypeRef().cast_mut().cast()
        }

        fn attribute(&self, name: &str) -> Result<Self, String> {
            let mut value = ptr::null();
            let name = CFString::new(name);
            unsafe {
                if AXUIElementCopyAttributeValue(self.raw(), name.as_concrete_TypeRef(), &mut value)
                    != 0
                {
                    return Err(FOCUS.into());
                }
                Self::owned(value.cast_mut().cast())
            }
        }

        /// Any attribute value, for the debug log. Returns None when absent.
        fn value(&self, name: &str) -> Option<CFType> {
            let mut value = ptr::null();
            let name = CFString::new(name);
            unsafe {
                if AXUIElementCopyAttributeValue(self.raw(), name.as_concrete_TypeRef(), &mut value)
                    != 0
                    || value.is_null()
                {
                    return None;
                }
                Some(CFType::wrap_under_create_rule(value))
            }
        }

        fn text(&self, name: &str) -> Option<String> {
            self.value(name)?
                .downcast::<CFString>()
                .map(|s| s.to_string())
        }

        fn focused(&self, target: &Target) -> bool {
            if let Ok(app) = self.attribute(kAXFocusedApplicationAttribute) {
                let mut pid = 0;
                if unsafe { AXUIElementGetPid(app.raw(), &mut pid) } == 0 {
                    return pid == target.pid;
                }
            }
            // Chromium browsers such as Ardia often expose no focused app to
            // Accessibility; fall back to the app macOS reports as frontmost.
            frontmost() == Some(target.pid)
        }
    }
    fn frontmost() -> Option<i32> {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| app.processIdentifier())
    }

    /// What has keyboard focus right now: app, element role, and the start of
    /// its text. Read-only; used to check in the log where input really went.
    pub fn focus() -> serde_json::Value {
        fn clip(text: String, limit: usize) -> String {
            let mut short: String = text.chars().take(limit).collect();
            if short.len() < text.len() {
                short.push('…');
            }
            short
        }
        if !unsafe { AXIsProcessTrusted() } {
            return serde_json::json!({"error":"accessibility not granted"});
        }
        let Ok(system) = (unsafe { Element::owned(AXUIElementCreateSystemWide()) }) else {
            return serde_json::Value::Null;
        };
        let Ok(app) = system.attribute(kAXFocusedApplicationAttribute) else {
            let front = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication();
            return serde_json::json!({
                "app": front.as_ref().and_then(|a| a.localizedName()).map(|n| n.to_string()),
                "pid": front.map(|a| a.processIdentifier()),
                "note": "no Accessibility focus; frontmost app shown",
            });
        };
        let mut pid = 0;
        unsafe { AXUIElementGetPid(app.raw(), &mut pid) };
        let name = app.text(kAXTitleAttribute);
        let element = app.attribute(kAXFocusedUIElementAttribute).ok();
        let window = app
            .attribute(kAXFocusedWindowAttribute)
            .ok()
            .and_then(|w| w.text(kAXTitleAttribute));
        let field = element.as_ref().map(|e| {
            let text = e.text(kAXValueAttribute);
            serde_json::json!({
                "role": e.text(kAXRoleAttribute),
                "title": e.text(kAXTitleAttribute).or_else(|| e.text(kAXDescriptionAttribute)),
                "selected": e.text(kAXSelectedTextAttribute).map(|t| clip(t, 200)),
                "chars": text.as_ref().map(|t| t.chars().count()),
                "text": text.map(|t| clip(t, 600)),
            })
        });
        serde_json::json!({"app":name,"pid":pid,"window":window,"element":field})
    }

    fn front_window(pid: i32) -> Option<Element> {
        if pid <= 0 || !unsafe { AXIsProcessTrusted() } {
            return None;
        }
        let app = unsafe { Element::owned(AXUIElementCreateApplication(pid)) }.ok()?;
        app.attribute(kAXFocusedWindowAttribute)
            .or_else(|_| app.attribute(kAXMainWindowAttribute))
            .ok()
    }

    // Process identity alone is ambiguous when two app windows are open.
    // Some canvas apps expose no AX geometry; retain the existing PID check there.
    fn on_display(window: &Element, target: &Target) -> bool {
        let Some(at): Option<CGPoint> = geometry(window, kAXPositionAttribute, kAXValueTypeCGPoint)
        else {
            return true;
        };
        let Some(size): Option<core_graphics::geometry::CGSize> =
            geometry(window, kAXSizeAttribute, kAXValueTypeCGSize)
        else {
            return true;
        };
        size.width <= 0.
            || size.height <= 0.
            || target.contains_window(at.x, at.y, size.width, size.height)
    }

    /// Title and file of the front window of `pid`, so the model knows which
    /// document it edits and where it lives on disk (to run it, for example).
    pub fn window(target: &Target) -> Option<String> {
        let window = front_window(target.pid).filter(|w| on_display(w, target))?;
        let title = window.text(kAXTitleAttribute).unwrap_or_default();
        let file = window
            .text(kAXDocumentAttribute)
            .filter(|url| url.starts_with("file://"))
            .map(|url| super::file_path(&url));
        match file {
            Some(path) if title.is_empty() => Some(format!("arquivo {path}")),
            Some(path) => Some(format!("{title} (arquivo {path})")),
            None if title.is_empty() => None,
            None => Some(title),
        }
    }

    fn geometry<T: Default>(window: &Element, name: &str, kind: AXValueType) -> Option<T> {
        let value = window.value(name)?;
        let mut out = T::default();
        let ok = unsafe {
            AXValueGetValue(
                value.as_CFTypeRef().cast_mut().cast(),
                kind,
                (&mut out as *mut T).cast(),
            )
        };
        ok.then_some(out)
    }

    fn set_geometry<T>(window: &Element, name: &str, kind: AXValueType, value: &T) -> bool {
        unsafe {
            let raw = AXValueCreate(kind, (value as *const T).cast());
            if raw.is_null() {
                return false;
            }
            let value = CFType::wrap_under_create_rule(raw.cast());
            let name = CFString::new(name);
            AXUIElementSetAttributeValue(
                window.raw(),
                name.as_concrete_TypeRef(),
                value.as_CFTypeRef(),
            ) == 0
        }
    }

    /// Brings the frontmost app's window onto `target` when it sits on another
    /// display or is minimized, so the agent can see what it opened. Returns
    /// what happened, for the log.
    pub fn bring(target: &Target) -> Option<String> {
        use core_foundation::boolean::CFBoolean;
        use core_graphics::geometry::CGSize;
        let front = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = front.processIdentifier();
        if pid == std::process::id() as i32 {
            return None;
        }
        let name = front
            .localizedName()
            .map(|n| n.to_string())
            .unwrap_or_default();
        let Some(window) = front_window(pid) else {
            return Some(format!("{name}: no window"));
        };
        let minimized = window
            .value(kAXMinimizedAttribute)
            .and_then(|v| v.downcast::<CFBoolean>())
            .is_some_and(bool::from);
        if minimized {
            let no = CFBoolean::false_value();
            let attribute = CFString::new(kAXMinimizedAttribute);
            unsafe {
                AXUIElementSetAttributeValue(
                    window.raw(),
                    attribute.as_concrete_TypeRef(),
                    no.as_CFTypeRef(),
                );
            }
        }
        let at: CGPoint = geometry(&window, kAXPositionAttribute, kAXValueTypeCGPoint)?;
        let inside = at.x >= target.x
            && at.x < target.x + target.width
            && at.y >= target.y
            && at.y < target.y + target.height;
        let mut done = if minimized { "restored" } else { "" }.to_string();
        if !inside {
            if window
                .value("AXFullScreen")
                .and_then(|v| v.downcast::<CFBoolean>())
                .is_some_and(bool::from)
            {
                return Some(format!("{name}: full screen on another display"));
            }
            let size: CGSize = geometry(&window, kAXSizeAttribute, kAXValueTypeCGSize)?;
            let fit = CGSize::new(
                size.width.min(target.width - 80.),
                size.height.min(target.height - 80.),
            );
            let origin = CGPoint::new(target.x + 40., target.y + 40.);
            set_geometry(&window, kAXPositionAttribute, kAXValueTypeCGPoint, &origin);
            set_geometry(&window, kAXSizeAttribute, kAXValueTypeCGSize, &fit);
            done = format!("{done} moved from ({}, {})", at.x, at.y);
        }
        let raise = CFString::new(kAXRaiseAction);
        unsafe { AXUIElementPerformAction(window.raw(), raise.as_concrete_TypeRef()) };
        Some(format!(
            "{name}: {}",
            if done.is_empty() {
                "already here"
            } else {
                done.trim()
            }
        ))
    }

    fn position(target: &Target, x: f64, y: f64) -> Result<CGPoint, String> {
        let axis = |origin: f64, size: f64, fraction: f64| {
            if !(0.0..=1.0).contains(&fraction) || size < 1.0 {
                return Err("Coordenadas inválidas.".to_string());
            }
            // The far edge belongs to the neighboring window.
            Ok(origin + (size * fraction).min(size - 1.0))
        };
        Ok(CGPoint::new(
            axis(target.x, target.width, x)?,
            axis(target.y, target.height, y)?,
        ))
    }

    fn chord(key: &str) -> Result<(u16, CGEventFlags), String> {
        const DENIED: &str = "Tecla não permitida.";
        let (modifiers, base) = crate::provider::chord(key).ok_or(DENIED)?;
        let mut flags = CGEventFlags::empty();
        for modifier in modifiers {
            flags |= match modifier {
                "cmd" => CGEventFlags::CGEventFlagCommand,
                "ctrl" => CGEventFlags::CGEventFlagControl,
                "shift" => CGEventFlags::CGEventFlagShift,
                _ => CGEventFlags::CGEventFlagAlternate,
            };
        }
        // Virtual key codes of the ANSI layout; the app maps them to its shortcut.
        let code = match base.as_str() {
            "enter" => KeyCode::RETURN,
            "tab" => KeyCode::TAB,
            "escape" => KeyCode::ESCAPE,
            "backspace" => KeyCode::DELETE,
            "delete" => KeyCode::FORWARD_DELETE,
            "space" => KeyCode::SPACE,
            "up" => KeyCode::UP_ARROW,
            "down" => KeyCode::DOWN_ARROW,
            "left" => KeyCode::LEFT_ARROW,
            "right" => KeyCode::RIGHT_ARROW,
            "home" => KeyCode::HOME,
            "end" => KeyCode::END,
            "pageup" => KeyCode::PAGE_UP,
            "pagedown" => KeyCode::PAGE_DOWN,
            "f1" => KeyCode::F1,
            "f2" => KeyCode::F2,
            "f3" => KeyCode::F3,
            "f4" => KeyCode::F4,
            "f5" => KeyCode::F5,
            "f6" => KeyCode::F6,
            "f7" => KeyCode::F7,
            "f8" => KeyCode::F8,
            "f9" => KeyCode::F9,
            "f10" => KeyCode::F10,
            "f11" => KeyCode::F11,
            "f12" => KeyCode::F12,
            other => {
                const ANSI: &[(char, u16)] = &[
                    ('a', 0x00),
                    ('s', 0x01),
                    ('d', 0x02),
                    ('f', 0x03),
                    ('h', 0x04),
                    ('g', 0x05),
                    ('z', 0x06),
                    ('x', 0x07),
                    ('c', 0x08),
                    ('v', 0x09),
                    ('b', 0x0B),
                    ('q', 0x0C),
                    ('w', 0x0D),
                    ('e', 0x0E),
                    ('r', 0x0F),
                    ('y', 0x10),
                    ('t', 0x11),
                    ('1', 0x12),
                    ('2', 0x13),
                    ('3', 0x14),
                    ('4', 0x15),
                    ('6', 0x16),
                    ('5', 0x17),
                    ('=', 0x18),
                    ('9', 0x19),
                    ('7', 0x1A),
                    ('-', 0x1B),
                    ('8', 0x1C),
                    ('0', 0x1D),
                    (']', 0x1E),
                    ('o', 0x1F),
                    ('u', 0x20),
                    ('[', 0x21),
                    ('i', 0x22),
                    ('p', 0x23),
                    ('l', 0x25),
                    ('j', 0x26),
                    ('\'', 0x27),
                    ('k', 0x28),
                    (';', 0x29),
                    ('\\', 0x2A),
                    (',', 0x2B),
                    ('/', 0x2C),
                    ('n', 0x2D),
                    ('m', 0x2E),
                    ('.', 0x2F),
                    ('`', 0x32),
                ];
                let c = other.chars().next().ok_or(DENIED)?;
                ANSI.iter()
                    .find(|(k, _)| *k == c)
                    .map(|(_, code)| *code)
                    .ok_or(DENIED)?
            }
        };
        Ok((code, flags))
    }

    fn source() -> Result<CGEventSource, String> {
        CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| EVENT.into())
    }

    /// Events go through the HID tap one at a time, so the focused app sees them in order.
    fn press(code: u16, flags: CGEventFlags, text: Option<&str>) -> Result<(), String> {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source()?, code, down).map_err(|_| EVENT)?;
            event.set_flags(flags);
            if let Some(value) = text {
                event.set_string(value);
            }
            event.post(CGEventTapLocation::HID);
            thread::sleep(Duration::from_millis(4));
        }
        Ok(())
    }

    fn clipboard() -> Option<Vec<u8>> {
        Command::new("/usr/bin/pbpaste")
            .env("LANG", "en_US.UTF-8")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout)
    }

    fn set_clipboard(data: &[u8]) -> Result<(), String> {
        let mut child = Command::new("/usr/bin/pbcopy")
            .env("LANG", "en_US.UTF-8")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| "Falha ao usar a área de transferência.")?;
        child
            .stdin
            .take()
            .ok_or("Falha ao usar a área de transferência.")?
            .write_all(data)
            .map_err(|_| "Falha ao usar a área de transferência.")?;
        if !child.wait().is_ok_and(|status| status.success()) {
            return Err("Falha ao usar a área de transferência.".into());
        }
        Ok(())
    }

    /// Walk only the focused document, never switch tabs or change selection.
    pub fn read_document(target: &Target, active: impl Fn() -> bool) -> Result<String, String> {
        use core_foundation::array::CFArray;
        let Some(window) = front_window(target.pid).filter(|w| on_display(w, target)) else {
            return Ok(String::new());
        };
        let app = unsafe { Element::owned(AXUIElementCreateApplication(target.pid)) }?;
        let mut root = window;
        if let Ok(mut node) = app.attribute(kAXFocusedUIElementAttribute) {
            for _ in 0..32 {
                match node.text(kAXRoleAttribute).as_deref() {
                    Some("AXWebArea" | "AXTextArea") => {
                        root = node;
                        break;
                    }
                    Some("AXWindow") => break,
                    _ => {}
                }
                let Ok(parent) = node.attribute(kAXParentAttribute) else {
                    break;
                };
                node = parent;
            }
        }
        let start = std::time::Instant::now();
        let mut stack = vec![root];
        let mut output = String::new();
        let mut visited = 0;
        while let Some(node) = stack.pop() {
            if !active() {
                return Err("Cancelado.".into());
            }
            if visited >= 3000
                || output.len() >= 500_000
                || start.elapsed() > Duration::from_millis(1500)
            {
                output.push_str("\n[Leitura parcial: limite local]");
                break;
            }
            visited += 1;
            unsafe { AXUIElementSetMessagingTimeout(node.raw(), 0.15) };
            let role = node.text(kAXRoleAttribute).unwrap_or_default();
            let value = match role.as_str() {
                "AXStaticText" | "AXTextArea" | "AXHeading" => node.text(kAXValueAttribute),
                "AXImage" => node
                    .text(kAXDescriptionAttribute)
                    .map(|s| format!("[Imagem: {s}]")),
                "AXTextField" | "AXSecureTextField" | "AXToolbar" | "AXMenuBar" => continue,
                _ => None,
            };
            if let Some(text) = value.filter(|s| !s.trim().is_empty()) {
                output.extend(text.trim().chars().take(500_000 - output.len()));
                output.push('\n');
                continue;
            }
            let Some(children) = node
                .value(kAXChildrenAttribute)
                .and_then(|v| v.downcast::<CFArray>())
            else {
                continue;
            };
            let count = (children.len() as usize).min(3000usize.saturating_sub(stack.len()));
            for i in (0..count).rev() {
                if let Some(child) = children.get(i as _) {
                    let value = unsafe { CFType::wrap_under_get_rule(*child) };
                    if value.type_of() == unsafe { AXUIElementGetTypeID() } {
                        stack.push(Element(value));
                    }
                }
            }
        }
        Ok(output)
    }

    /// Multi-line text is pasted so editors keep its exact indentation.
    fn paste(text: &str) -> Result<(), String> {
        let previous = clipboard();
        set_clipboard(text.as_bytes())?;
        thread::sleep(Duration::from_millis(60));
        let result = press(KeyCode::ANSI_V, CGEventFlags::CGEventFlagCommand, None);
        thread::sleep(Duration::from_millis(350));
        if let Some(previous) = previous {
            let _ = set_clipboard(&previous);
        }
        result
    }

    pub fn execute(
        target: &Target,
        action: &Action,
        active: impl Fn() -> bool,
    ) -> Result<(), String> {
        action.validate()?;
        let check_active = || {
            if active() {
                Ok(())
            } else {
                Err("Interrompido.")
            }
        };
        let point = match action {
            Action::Click { x, y }
            | Action::Drag { x, y, .. }
            | Action::MultiClick { x, y, .. } => Some(position(target, *x, *y)?),
            Action::Scroll { .. } => Some(position(target, 0.5, 0.5)?),
            Action::Key { .. } | Action::Type { .. } => None,
            _ => return Err("Esta ação não gera eventos de entrada.".into()),
        };
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Autorize o app em Privacidade e Segurança → Acessibilidade.".into());
        }
        if !crate::capture::aligned(target) {
            return Err(CHANGED.into());
        }
        let system = unsafe { Element::owned(AXUIElementCreateSystemWide())? };
        check_active()?;
        if point.is_none() && !system.focused(target) {
            if target.pid <= 0 {
                return Err(FOCUS.into());
            }
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(target.pid)
                .ok_or(CHANGED)?;
            app.activateWithOptions(NSApplicationActivationOptions::empty());
            let wait = || {
                for _ in 0..12 {
                    thread::sleep(Duration::from_millis(40));
                    if system.focused(target) {
                        return true;
                    }
                }
                false
            };
            // macOS 14+ may refuse activation requested by a background app;
            // LaunchServices brings it forward reliably.
            if !wait() {
                if let Some(bundle) = app.bundleIdentifier().map(|id| id.to_string()) {
                    let _ = Command::new("/usr/bin/open").args(["-b", &bundle]).status();
                    wait();
                }
            }
            if !crate::capture::aligned(target) {
                return Err(CHANGED.into());
            }
        }
        check_active()?;
        if point.is_none() && !system.focused(target) {
            return Err(FOCUS.into());
        }
        if point.is_none() && front_window(target.pid).is_some_and(|w| !on_display(&w, target)) {
            return Err("A janela ativa está em outro monitor. Clique na janela desejada e tente novamente.".into());
        }
        if let Some(point) = point {
            check_active()?;
            if let Action::Drag { to_x, to_y, .. } = action {
                let end = position(target, *to_x, *to_y)?;
                let mouse = |kind, at| {
                    CGEvent::new_mouse_event(source()?, kind, at, CGMouseButton::Left)
                        .map_err(|_| EVENT.to_string())
                };
                // Prepare the release before pressing. Even cancellation or a
                // failed intermediate event must not leave the button down.
                let release = mouse(CGEventType::LeftMouseUp, point)?;
                let mut at = point;
                mouse(CGEventType::LeftMouseDown, point)?.post(CGEventTapLocation::HID);
                let result = (|| -> Result<(), String> {
                    for i in 1..=18 {
                        thread::sleep(Duration::from_millis(12));
                        check_active()?;
                        let t = i as f64 / 18.;
                        let next = CGPoint::new(
                            point.x + (end.x - point.x) * t,
                            point.y + (end.y - point.y) * t,
                        );
                        mouse(CGEventType::LeftMouseDragged, next)?.post(CGEventTapLocation::HID);
                        at = next;
                    }
                    Ok(())
                })();
                release.set_location(at);
                release.post(CGEventTapLocation::HID);
                result?;
            } else if let Action::Scroll { delta } = action {
                let event =
                    CGEvent::new_scroll_event(source()?, 1, 1, *delta, 0, 0).map_err(|_| EVENT)?;
                event.set_location(point);
                event.post(CGEventTapLocation::HID);
            } else {
                let mouse = |kind| {
                    CGEvent::new_mouse_event(source()?, kind, point, CGMouseButton::Left)
                        .map_err(|_| EVENT.to_string())
                };
                let count = match action {
                    Action::MultiClick { count, .. } => i64::from(*count),
                    _ => 1,
                };
                // Each press carries its running click count, as a real double click does.
                for state in 1..=count {
                    for event in [
                        mouse(CGEventType::LeftMouseDown)?,
                        mouse(CGEventType::LeftMouseUp)?,
                    ] {
                        event.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, state);
                        event.post(CGEventTapLocation::HID);
                    }
                    thread::sleep(Duration::from_millis(30));
                }
            }
        } else if let Action::Key { key } = action {
            let (code, flags) = chord(key)?;
            press(code, flags, None)?;
        } else if let Action::Type { text } = action {
            if text.contains(['\n', '\t']) || text.chars().count() > 280 {
                paste(text)?;
            } else {
                for (index, c) in text.chars().enumerate() {
                    if index % 20 == 0 {
                        check_active()?;
                        if !system.focused(target) {
                            return Err(FOCUS.into());
                        }
                    }
                    press(0, CGEventFlags::empty(), Some(c.encode_utf8(&mut [0; 4])))?;
                    thread::sleep(Duration::from_millis(12));
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn coordinates_use_logical_points_and_stay_inside_window() {
            let target = Target {
                id: 1,
                pid: 42,

                x: 75.,
                y: 30.,
                width: 800.,
                height: 600.,
            };
            let first = position(&target, 0.5, 0.25).unwrap();
            let edge = position(&target, 1., 1.).unwrap();
            assert_eq!((first.x, first.y), (475., 180.));
            assert_eq!((edge.x, edge.y), (874., 629.));
            assert!(position(&target, -0.1, 0.).is_err());
            assert!(position(&target, 0., f64::NAN).is_err());
        }

        #[test]
        fn display_to_left_uses_negative_global_coordinates() {
            let display = Target {
                id: 2,
                pid: 42,
                x: -1470.,
                y: 124.,
                width: 1470.,
                height: 956.,
            };
            let center = position(&display, 0.5, 0.5).unwrap();
            assert_eq!((center.x, center.y), (-735., 602.));
        }

        #[test]
        fn rejects_arbitrary_shortcuts() {
            assert_eq!(chord("cmd+f").unwrap().0, KeyCode::ANSI_F);
            let (code, flags) = chord("cmd+shift+left").unwrap();
            assert_eq!(code, KeyCode::LEFT_ARROW);
            assert!(flags.contains(CGEventFlags::CGEventFlagShift));
            assert!(chord("cmd+q").is_err());
            assert!(chord("cmd+w").is_err());
            assert!(chord("alt+cmd+escape").is_err());
            assert!(chord("ctrl+cmd+q").is_err());
            assert_eq!(chord("cmd+shift+p").unwrap().0, 0x23);
            assert_eq!(chord("ctrl+`").unwrap().0, 0x32);
            assert!(chord("ctrl+j")
                .unwrap()
                .1
                .contains(CGEventFlags::CGEventFlagControl));
            assert_eq!(chord("cmd+shift+s").unwrap().0, KeyCode::ANSI_S);
            assert!(chord("cmd+cmd+a").is_err());
            assert!(chord("hyper+a").is_err());
        }
    }
}
