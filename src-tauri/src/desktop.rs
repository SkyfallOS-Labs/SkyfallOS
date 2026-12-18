use crate::provider::Action;
use std::process::Command;
use tauri::{Emitter, Manager, WebviewWindow};

pub fn open(app: &str) -> Result<(), String> {
    Action::Open { app: app.into() }.validate()?;
    let result = Command::new("/usr/bin/open")
        .args(["-a", app])
        .output()
        .map_err(|_| "Erro ao abrir o app.")?;
    if result.status.success() {
        Ok(())
    } else {
        Err(format!("Aplicativo indisponível: {app}"))
    }
}

pub fn card(window: &WebviewWindow, text: &str) -> Result<(), String> {
    let layer = crate::overlay(window.app_handle());
    layer
        .emit_to("overlay", "card", text)
        .map_err(|e| e.to_string())?;
    layer.show().map_err(|e| e.to_string())
}

/// Shows what was heard in a small tag that never replaces the answer card.
#[tauri::command]
pub fn heard(window: WebviewWindow, text: String) -> Result<(), String> {
    crate::panel(&window)?;
    let text: String = text.chars().take(160).collect();
    let layer = crate::overlay(window.app_handle());
    layer
        .emit_to("overlay", "heard", text)
        .map_err(|e| e.to_string())?;
    layer.show().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn local(window: WebviewWindow, action: Action) -> Result<(), String> {
    crate::panel(&window)?;
    action.validate()?;
    match action {
        Action::Overlay { text } => card(&window, &text),
        Action::Open { app } => crate::blocking(move || open(&app)).await,
        _ => Err("Comando local inválido.".into()),
    }
}

#[tauri::command]
pub async fn note(
    window: WebviewWindow,
    document: Option<String>,
    text: String,
) -> Result<String, String> {
    crate::panel(&window)?;
    if text.len() > 16384 {
        return Err("Trecho muito longo.".into());
    }
    let script = r#"on run argv
        tell application "TextEdit"
            activate
            if item 1 of argv is "" then
                set d to make new document
            else
                set d to document (item 1 of argv)
            end if
            if item 2 of argv is not "" then
                set text of d to (text of d as text) & (item 2 of argv) & return
            end if
            return name of d
        end tell
    end run"#;
    crate::blocking(move || {
    let result=Command::new("/usr/bin/osascript").args(["-e",script,"--",&document.unwrap_or_default(),&text]).output().map_err(|_|"Falha ao abrir o Editor de Texto.")?;
    if !result.status.success(){return Err("Confira se a nota está aberta e autorize o Skyfall em Privacidade e Segurança → Automação → Editor de Texto.".into())}
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())
    }).await
}

pub fn description(action: &Action) -> String {
    match action {
        Action::Open { app } => format!("Abrir {app}?"),
        Action::Type { text } => format!("Digitar “{text}”?"),
        Action::Key { key } => format!("Pressionar {key}?"),
        Action::Scroll { delta } => format!("Rolar {delta} linhas?"),
        _ => "Permitir esta ação?".into(),
    }
}

#[tauri::command]
pub async fn note_titles(window: WebviewWindow) -> Result<Vec<String>, String> {
    crate::panel(&window)?;
    crate::blocking(|| {
        let script = r#"tell application "Notes"
            set titles to {}
            repeat with n from 1 to (count of notes)
                if n > 12 then exit repeat
                set end of titles to name of note n
            end repeat
            set AppleScript's text item delimiters to linefeed
            return titles as text
        end tell"#;
        let result = Command::new("/usr/bin/osascript")
            .args(["-e", script])
            .output()
            .map_err(|_| "Não foi possível consultar o Notas.")?;
        if !result.status.success() {
            return Err(
                "Autorize o Skyfall em Privacidade e Segurança → Automação → Notas.".into(),
            );
        }
        Ok(String::from_utf8_lossy(&result.stdout)
            .lines()
            .map(|s| s.chars().take(60).collect())
            .collect())
    })
    .await
}

#[cfg(all(target_os = "macos", test))]
#[test]
#[ignore = "opens Calculator on the local desktop"]
fn open_app_without_screen_access() {
    open("Calculator").unwrap();
}
