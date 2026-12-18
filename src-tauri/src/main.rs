mod capture;
mod credentials;
mod desktop;
mod input;
mod provider;
mod voice;

use capture::Target;
use provider::{Action, Config};
use serde_json::json;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tokio::sync::oneshot;

#[derive(Default)]
struct Runtime {
    display: Option<u32>,
    selection: Option<capture::Selection>,
    generation: u64,
    cancel: Option<oneshot::Sender<()>>,
    approval: Option<oneshot::Sender<()>>,
    mic: Option<oneshot::Sender<()>>,
    /// What the user said while a task runs; read by the task at its next step.
    inbox: Vec<String>,
    /// Drawings that rewrite themselves for each phrase heard.
    live: Vec<provider::Live>,
    /// Display the drawings are on, and the last phrases they saw.
    canvas: Option<Target>,
    recent: Vec<String>,
}
type Shared = Mutex<Runtime>;
fn panel(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Acesso restrito ao painel.".into())
    }
}
fn overlay(app: &AppHandle) -> WebviewWindow {
    app.get_webview_window("overlay").unwrap()
}
/// Removes drawings: one by id, or all of them with an empty id.
fn erase(app: &AppHandle, id: &str) {
    let shared = app.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.live.retain(|w| !id.is_empty() && w.id != id);
    if state.live.is_empty() {
        state.recent.clear();
    }
    let count = state.live.len();
    drop(state);
    let _ = overlay(app).emit_to("overlay", "erase", id);
    let _ = app.emit_to("main", "live", count);
}
/// Shows or updates a drawing on the overlay, in the overlay's own pixels.
fn draw(app: &AppHandle, canvas: &Target, widget: &provider::Live) -> Result<(), String> {
    let layer = overlay(app);
    layer
        .emit_to(
            "overlay",
            "draw",
            json!({"id":widget.id,"style":widget.style,"text":widget.text,
                   "x":widget.x*canvas.width,"y":widget.y*canvas.height,
                   "w":widget.w*canvas.width,"h":widget.h*canvas.height}),
        )
        .map_err(|e| e.to_string())?;
    layer.show().map_err(|e| e.to_string())
}
fn place(app: &AppHandle, canvas: &Target, action: &Action) -> Result<(), String> {
    match action {
        Action::Erase { id } => erase(app, id),
        Action::Draw { id, style, x, y, w, h, text, live, follow } => {
            let widget = provider::Live {
                id: id.clone(),
                style: style.clone(),
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                text: text.clone(),
                live: live.trim().to_owned(),
                follow: follow.trim().to_owned(),
            };
            draw(app, canvas, &widget)?;
            let shared = app.state::<Shared>();
            let mut state = shared.lock().unwrap();
            state.canvas = Some(canvas.clone());
            state.live.retain(|w| w.id != widget.id);
            if !widget.live.is_empty() {
                state.live.push(widget);
            }
            let count = state.live.len();
            drop(state);
            let _ = app.emit_to("main", "live", count);
        }
        _ => {}
    }
    Ok(())
}
/// One live update runs at a time, so counters never read a stale value.
static LIVE_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Applies a phrase heard to the live drawings. Returns true when the phrase
/// is a request for Skyfall itself (or nothing is live), so the panel handles
/// it as a command.
#[tauri::command]
async fn live(window: WebviewWindow, text: String) -> Result<bool, String> {
    panel(&window)?;
    let app = window.app_handle().clone();
    let _turn = LIVE_TURN.lock().await;
    let (widgets, recent, canvas, selection) = {
        let shared = app.state::<Shared>();
        let state = shared.lock().unwrap();
        if state.live.is_empty() {
            return Ok(true);
        }
        (state.live.clone(), state.recent.clone(), state.canvas.clone(), state.selection.clone())
    };
    let Some(canvas) = canvas else { return Ok(true) };
    let follows = widgets.iter().any(|w| !w.follow.is_empty());
    let jpeg = if follows {
        let id = canvas.id;
        blocking(move || capture::grab(id, selection)).await.ok().map(|(_, j)| j)
    } else {
        None
    };
    let config = credentials::config(false).await?;
    let started = std::time::Instant::now();
    let update = provider::live(&config, jpeg.as_deref(), &text, &recent, &widgets).await;
    log(&format!(
        "live {text:?} -> {} ({} ms)",
        match &update {
            Ok(u) if u.command => "command for Skyfall".to_string(),
            Ok(u) => serde_json::to_string(
                &u.widgets.iter().map(|w| (&w.id, &w.text)).collect::<Vec<_>>()
            )
            .unwrap_or_default(),
            Err(e) => format!("ERROR {e}"),
        },
        started.elapsed().as_millis()
    ));
    let update = update?;
    if update.command {
        return Ok(true);
    }
    let shared = app.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.recent.push(text.chars().take(500).collect());
    if state.recent.len() > 8 {
        state.recent.remove(0);
    }
    let mut changed = Vec::new();
    for patch in update.widgets {
        let Some(widget) = state.live.iter_mut().find(|w| w.id == patch.id) else {
            continue;
        };
        widget.text = patch.text.chars().take(3000).collect();
        let inside = [patch.x, patch.y, patch.w, patch.h].iter().all(|v| (0.0..=1.0).contains(v))
            && patch.w > 0.0
            && patch.h > 0.0;
        if !widget.follow.is_empty() && inside {
            (widget.x, widget.y, widget.w, widget.h) = (patch.x, patch.y, patch.w, patch.h);
        }
        changed.push(widget.clone());
    }
    drop(state);
    for widget in changed {
        draw(&app, &canvas, &widget)?;
    }
    Ok(false)
}
fn stop(app: &AppHandle) {
    erase(app, "");
    let shared = app.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.generation += 1;
    state.cancel.take();
    state.approval.take();
    state.mic.take();
    drop(state);
    let _ = overlay(app).hide();
    let _ = app.emit_to("main", "stopped", ());
}
/// Ends the running task but keeps listening, so a spoken correction can
/// take over right away.
fn cancel(app: &AppHandle) {
    let shared = app.state::<Shared>();
    let mut state = shared.lock().unwrap();
    if state.cancel.is_none() {
        return;
    }
    state.generation += 1;
    state.cancel.take();
    state.approval.take();
    drop(state);
    log("   cancelled by a spoken correction");
    unmark(app);
}

#[tauri::command]
fn control(window: WebviewWindow, action: String) -> Result<(), String> {
    panel(&window)?;
    let shared = window.state::<Shared>();
    match action.as_str() {
        "ready" => window.show().map_err(|e| e.to_string())?,
        "clear" => {
            erase(window.app_handle(), "");
            overlay(window.app_handle())
                .hide()
                .map_err(|e| e.to_string())?
        }
        "stop" => stop(window.app_handle()),
        "cancel" => cancel(window.app_handle()),
        "expand" => resize(&window, true)?,
        "collapse" => resize(&window, false)?,
        "quit" => window.app_handle().exit(0),
        "approve" => shared
            .lock()
            .unwrap()
            .approval
            .take()
            .ok_or("Nenhuma ação pendente.")?
            .send(())
            .map_err(|_| "Ação cancelada.")?,
        _ => return Err("Comando inválido.".into()),
    }
    Ok(())
}
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "Falha no sistema.")?
}
#[tauri::command]
async fn dictate(
    window: WebviewWindow,
    transcripts: tauri::ipc::Channel<String>,
) -> Result<(), String> {
    panel(&window)?;
    let shared = window.state::<Shared>();
    let (cancel, mut canceled) = oneshot::channel();
    let generation = {
        let mut state = shared.lock().unwrap();
        if state.mic.is_some() {
            return Err("Microfone em uso.".into());
        }
        state.mic = Some(cancel);
        state.generation
    };
    let (audio, mut clips) = tokio::sync::mpsc::channel(4);
    let handle = window.app_handle().clone();
    let recording = blocking(move || voice::record(audio, handle));
    let transcribing = async {
        let config = credentials::config(true).await?;
        while let Some(wav) = clips.recv().await {
            let _ = window.emit_to("main", "transcribing", true);
            let text = provider::transcribe(&config, wav, "audio/wav").await?;
            let _ = window.emit_to("main", "transcribing", false);
            transcripts.send(text).map_err(|_| "Painel desconectado.")?;
        }
        std::future::pending::<Result<(), String>>().await
    };
    let result = tokio::select! {
        biased;
        _=&mut canceled=>Ok(()),
        result=recording=>result,
        result=transcribing=>result,
    };
    let mut state = shared.lock().unwrap();
    if state.generation == generation {
        state.mic.take();
    }
    result
}
#[tauri::command]
fn screen_access(window: WebviewWindow, request: bool) -> Result<bool, String> {
    panel(&window)?;
    #[cfg(target_os = "macos")]
    {
        Ok(capture::allowed() || (request && core_graphics::access::ScreenCaptureAccess.request()))
    }
    #[cfg(not(target_os = "macos"))]
    Ok(false)
}
fn aligned(target: &Target) -> Result<(), String> {
    if !capture::aligned(target) {
        return Err("O monitor mudou. Repita a instrução.".into());
    }
    Ok(())
}
fn resize(window: &WebviewWindow, expanded: bool) -> Result<(), String> {
    let monitor = window
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("Tela indisponível")?;
    let scale = monitor.scale_factor();
    let screen = monitor.size().to_logical::<f64>(scale);
    let work = monitor.work_area();
    let width = if expanded { 420. } else { 172. };
    let height = if expanded {
        590_f64.min(screen.height - 72.)
    } else {
        46.
    };
    let x = (screen.width - width) / 2.;
    let y = work.position.y as f64 / scale + 6.;
    window
        .set_size(LogicalSize::new(width, height))
        .map_err(|e| e.to_string())?;
    window
        .set_position(LogicalPosition::new(x, y))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn displays(window: WebviewWindow) -> Result<Vec<Target>, String> {
    panel(&window)?;
    capture::screens()
}
fn position_overlay(app: &AppHandle, target: &Target) -> Result<(), String> {
    let layer = overlay(app);
    let origin = LogicalPosition::new(target.x, target.y);
    layer.set_position(origin).map_err(|e| e.to_string())?;
    layer
        .set_size(LogicalSize::new(target.width, target.height))
        .map_err(|e| e.to_string())?;
    layer.set_position(origin).map_err(|e| e.to_string())
}
#[tauri::command]
fn select_display(window: WebviewWindow, id: u32) -> Result<(), String> {
    panel(&window)?;
    let target = capture::screens()?
        .into_iter()
        .find(|screen| screen.id == id)
        .ok_or("Monitor desconectado.")?;
    overlay(window.app_handle())
        .hide()
        .map_err(|e| e.to_string())?;
    position_overlay(window.app_handle(), &target)?;
    let shared = window.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.display = Some(id);
    if state.selection.as_ref().is_some_and(|s| s.id != id) {
        state.selection = None;
    }
    Ok(())
}

#[tauri::command]
async fn share_monitor(window: WebviewWindow) -> Result<u32, String> {
    panel(&window)?;
    let selected = capture::pick(window.app_handle().clone()).await?;
    let id = selected.id;
    let test = selected.clone();
    blocking(move || capture::grab(id, Some(test)).map(|_| ())).await?;
    let shared = window.state::<Shared>();
    let mut state = shared.lock().unwrap();
    state.selection = Some(selected);
    state.display = Some(id);
    Ok(id)
}

/// Hides the agent cursor but keeps any answer card on screen.
fn unmark(app: &AppHandle) {
    let _ = app.emit_to("overlay", "unmark", ());
}

fn mark(app: &AppHandle, target: &Target, action: &Action) -> Result<(), String> {
    let layer = overlay(app);
    let (x, y, text) = match action {
        Action::Click { x, y } | Action::MultiClick { x, y, .. } => (*x, *y, ""),
        Action::Mark { x, y, text } => (*x, *y, text.as_str()),
        _ => return Ok(()),
    };
    layer
        .emit_to(
            "overlay",
            "mark",
            json!({
               "x":x*target.width,"y":y*target.height,"text":text
            }),
        )
        .map_err(|e| e.to_string())?;
    layer.show().map_err(|e| e.to_string())
}
const BLIND: &str = "Sem Gravação de Tela: seguindo sem ver o monitor.";
const BLIND_CLICK: &str = "Para clicar, o Skyfall precisa ver a tela. Libere a Gravação de Tela ou use Compartilhar monitor nos ajustes.";

/// Appends one line to ~/Library/Logs/Skyfall/agent.log for local debugging. Never logs keys.
fn log(line: &str) {
    use std::io::Write;
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let dir = std::path::Path::new(&home).join("Library/Logs/Skyfall");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("agent.log"))
    {
        let _ = writeln!(file, "{} {line}", timestamp());
    }
}

/// UTC time as 2026-12-18T21:30:05.123Z, without a date crate.
fn timestamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60,
        now.subsec_millis()
    )
}

/// The answer only promises work ("vou abrir…") instead of doing it.
fn promise(action: &Action) -> bool {
    let (Action::Done { text } | Action::Overlay { text }) = action else {
        return false;
    };
    let text = format!(" {} ", text.to_lowercase());
    [
        " vou ",
        " irei ",
        " i'll ",
        " i will ",
        " let me ",
        " agora vou",
    ]
    .iter()
    .any(|p| text.contains(p))
}

const VERIFY: &str = "{\"harness\":\"As ações acima JÁ foram executadas. A conclusão que veio junto foi descartada porque ainda não foi conferida. Olhe a imagem atual: se deu certo, responda só com done; se não, corrija. NÃO repita ações que já funcionaram.\"}";
const ACT: &str = "{\"harness\":\"Você respondeu prometendo uma ação sem executá-la. Não descreva o que vai fazer: execute agora com ações (open, click, type, key, scroll).\"}";

const MAX_BATCHES: usize = 20;
const REPEATED: &str = "{\"harness\":\"Você já mandou exatamente estas ações antes nesta tarefa e a tela não avançou. Não repita: tente outro caminho (atalho, menu, outro campo) ou use ask.\"}";
/// Characters of copied text handed to the model (~6k tokens).
const READ_LIMIT: usize = 24_000;

/// Whether the agent may open `app`: the user named it (or a common alias), or
/// it is already part of this task. Stops detours like opening Safari to look
/// for a page that is open in another browser.
fn may_open(app: &str, mentions: &str, opened: &[String]) -> bool {
    let name = app.trim().to_lowercase();
    if opened.iter().any(|o| o == &name) || mentions.contains(&name) {
        return true;
    }
    const ALIASES: &[(&str, &[&str])] = &[
        ("notes", &["nota", "notes"]),
        ("calculator", &["calculadora", "calculator", "conta"]),
        ("textedit", &["editor de texto", "textedit", "ditado"]),
        ("system settings", &["ajustes", "configura", "settings"]),
        (
            "calendar",
            &["calendário", "calendario", "agenda", "calendar"],
        ),
        ("mail", &["mail", "e-mail", "email"]),
        ("messages", &["mensage", "imessage", "messages"]),
        ("music", &["música", "musica", "music"]),
        ("photos", &["fotos", "photos"]),
        ("finder", &["finder", "pasta", "arquivo"]),
        ("google chrome", &["chrome"]),
        (
            "visual studio code",
            &["vscode", "vs code", "visual studio"],
        ),
    ];
    ALIASES
        .iter()
        .find(|(known, _)| *known == name)
        .is_some_and(|(_, words)| words.iter().any(|w| mentions.contains(w)))
}
/// Whether an app name the model used and a window owner are the same app
/// ("Zed" and "Zed Preview", "Visual Studio Code" and "Code").
fn same_app(name: &str, owner: &str) -> bool {
    let (a, b) = (name.trim().to_lowercase(), owner.trim().to_lowercase());
    !a.is_empty() && !b.is_empty() && (a == b || a.starts_with(&b) || b.starts_with(&a))
}
/// Task folders kept in ~/Library/Logs/Skyfall/tasks; older ones are deleted.
const KEEP_TASKS: usize = 40;

/// Everything needed to replay a task afterwards: one folder per task with
/// events.jsonl (one JSON object per line), the screenshots the model saw and
/// a final screenshot of the result. Local only; API keys are never written.
#[derive(Default)]
struct Trace {
    dir: Option<std::path::PathBuf>,
    display: Option<u32>,
}

impl Trace {
    fn start(prompt: &str) -> Self {
        let Some(home) = std::env::var_os("HOME") else {
            return Self::default();
        };
        let root = std::path::Path::new(&home).join("Library/Logs/Skyfall/tasks");
        if let Ok(entries) = std::fs::read_dir(&root) {
            let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            dirs.sort();
            let excess = dirs.len().saturating_sub(KEEP_TASKS - 1);
            for old in &dirs[..excess] {
                let _ = std::fs::remove_dir_all(old);
            }
        }
        let slug: String = prompt
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|w| !w.is_empty())
            .take(6)
            .collect::<Vec<_>>()
            .join("-");
        let stamp = timestamp().replace([':', '.'], "-");
        let dir = root.join(format!(
            "{stamp}-{}",
            slug.chars().take(48).collect::<String>()
        ));
        match std::fs::create_dir_all(&dir) {
            Ok(()) => Self {
                dir: Some(dir),
                display: None,
            },
            Err(_) => Self::default(),
        }
    }

    fn name(&self) -> String {
        self.dir
            .as_ref()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn event(&self, kind: &str, mut data: serde_json::Value) {
        use std::io::Write;
        let Some(dir) = &self.dir else { return };
        if !data.is_object() {
            data = json!({ "value": data });
        }
        data["t"] = json!(timestamp());
        data["kind"] = json!(kind);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("events.jsonl"))
        {
            let _ = writeln!(file, "{data}");
        }
    }

    fn image(&self, name: &str, jpeg: &[u8]) -> Option<String> {
        let dir = self.dir.as_ref()?;
        std::fs::write(dir.join(name), jpeg).ok()?;
        Some(name.to_owned())
    }
}

/// Where a normalized action point lands on screen, in logical points.
fn landing(target: &Target, action: &Action) -> serde_json::Value {
    match action {
        Action::Click { x, y } | Action::MultiClick { x, y, .. } | Action::Mark { x, y, .. } => {
            json!({
                "screen_x": (target.x + x * target.width).round(),
                "screen_y": (target.y + y * target.height).round(),
                "image_x": (x * capture::image_size(target.width, target.height).0 as f64).round(),
                "image_y": (y * capture::image_size(target.width, target.height).1 as f64).round(),
            })
        }
        _ => serde_json::Value::Null,
    }
}

async fn agent(
    app: &AppHandle,
    context: Vec<String>,
    config: Config,
    prompt: String,
    automatic: bool,
    generation: u64,
) -> Result<(), String> {
    log(&format!(
        "── task {prompt:?} model={} automatic={automatic} context_turns={}",
        config.model,
        context.len()
    ));
    let mut trace = Trace::start(&prompt);
    log(&format!("   details in tasks/{}", trace.name()));
    trace.event(
        "task",
        json!({"prompt":prompt,"model":config.model,"endpoint":config.endpoint,
               "automatic":automatic,"context":context}),
    );
    let started = std::time::Instant::now();
    let result = steps(
        app, context, config, &prompt, automatic, generation, &mut trace,
    )
    .await;
    let elapsed = started.elapsed().as_millis();
    match &result {
        Ok(()) => log(&format!("   finished in {elapsed} ms")),
        Err(error) => log(&format!("   error after {elapsed} ms: {error:?}")),
    }
    // Let the last action render, then keep a picture of the outcome.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let final_image = match trace.display {
        Some(id) => {
            let selection = app.state::<Shared>().lock().unwrap().selection.clone();
            blocking(move || capture::grab(id, selection))
                .await
                .ok()
                .and_then(|(_, jpeg)| trace.image("final.jpg", &jpeg))
        }
        None => None,
    };
    trace.event(
        "end",
        json!({"ok":result.is_ok(),"error":result.as_ref().err(),"ms":elapsed,
               "focus":blocking(|| Ok(input::focus())).await.ok(),"image":final_image}),
    );
    result
}

async fn steps(
    app: &AppHandle,
    context: Vec<String>,
    config: Config,
    prompt: &str,
    automatic: bool,
    generation: u64,
    trace: &mut Trace,
) -> Result<(), String> {
    let draft = prompt.to_lowercase().contains("slack");
    let mut history = context;
    let shared = app.state::<Shared>();
    let selected = shared.lock().unwrap().display;
    let screen = capture::screens()?
        .into_iter()
        .find(|t| selected.is_none_or(|id| id == t.id))
        .ok_or("Selecione um monitor conectado nos ajustes.")?;
    position_overlay(app, &screen)?;
    let id = screen.id;
    trace.display = Some(id);
    let mut warned = false;
    let mut nudged = false;
    // Apps the user referred to, by name or common Portuguese alias.
    let mut mentions = format!("{prompt} {}", history.join(" ")).to_lowercase();
    let mut batches: Vec<String> = Vec::new();
    let mut opened_apps: Vec<String> = Vec::new();
    let mut start_app = String::new();
    let bar = app.get_webview_window("main").unwrap();
    for step in 1..=MAX_BATCHES {
        // Speech heard while the task runs steers it right away instead of
        // waiting in a queue for the next task.
        let heard = std::mem::take(&mut shared.lock().unwrap().inbox);
        for text in heard {
            log(&format!("   user said during task: {text:?}"));
            trace.event("steer", json!({"step":step,"text":text}));
            mentions.push(' ');
            mentions.push_str(&text.to_lowercase());
            history.push(json!({"usuario_disse_agora":text}).to_string());
            let _ = app.emit_to("main", "consumed", &text);
        }
        aligned(&screen)?;
        let selection = shared.lock().unwrap().selection.clone();
        let (mut target, jpeg) = match blocking(move || capture::grab(id, selection)).await {
            Ok((target, jpeg)) => (target, Some(jpeg)),
            // Without Screen Recording the agent still acts on the front app by name.
            Err(_) => {
                if !warned {
                    warned = true;
                    let _ = app.emit_to("main", "notice", BLIND);
                }
                let mut target = screen.clone();
                target.pid = capture::front(&target).0;
                (target, None)
            }
        };
        let front = capture::front(&target).1;
        if step == 1 {
            start_app.clone_from(&front);
            opened_apps.push(front.to_lowercase());
            history.push(json!({"harness":format!(
                "A tarefa começou com {front} em primeiro plano. Páginas e documentos que o usuário cita estão nele."
            )}).to_string());
        }
        aligned(&screen)?;
        let pid = target.pid;
        let window = blocking(move || Ok(input::window(pid)))
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        let view = provider::Screen {
            jpeg: jpeg.as_deref(),
            front: &front,
            window: &window,
        };
        let asked = std::time::Instant::now();
        let result = provider::analyze(&config, &view, prompt, &history).await?;
        log(&format!(
            "   step {step} front={front:?} pid={} screen={} model_ms={} {}",
            target.pid,
            if jpeg.is_some() { "image" } else { "blind" },
            asked.elapsed().as_millis(),
            result.detail
        ));
        log(&format!(
            "     actions {}",
            serde_json::to_string(&result.actions).unwrap_or_default()
        ));
        if let Some(rejected) = &result.rejected {
            log(&format!("     dropped invalid action: {rejected}"));
        }
        let shot = jpeg
            .as_deref()
            .and_then(|j| trace.image(&format!("step-{step:02}.jpg"), j));
        trace.event(
            "step",
            json!({"step":step,"front":front,"pid":target.pid,"image":shot,
                   "screen":{"x":target.x,"y":target.y,"width":target.width,"height":target.height},
                   "image_size":jpeg.as_ref().map(|_| capture::image_size(target.width, target.height)),
                   "model_ms":asked.elapsed().as_millis(),"tokens":result.detail,
                   "history_sent":history,"raw":result.raw,"actions":result.actions,
                   "rejected":result.rejected}),
        );
        aligned(&target)?;
        let mut actions = result.actions;
        let signature = serde_json::to_string(&actions).unwrap_or_default();
        let repeats = batches
            .iter()
            .rev()
            .take(4)
            .filter(|b| **b == signature)
            .count();
        batches.push(signature);
        if repeats >= 2 && !actions.iter().any(Action::is_terminal) {
            log("     rejected: same batch already tried twice without progress");
            trace.event("repeat", json!({"step":step,"actions":actions}));
            history.push(REPEATED.into());
            continue;
        }
        if !nudged && actions.len() == 1 && promise(&actions[0]) {
            nudged = true;
            log("     rejected: answer promises work without doing it");
            trace.event(
                "nudge",
                json!({"step":step,"reason":"promise without action"}),
            );
            history.push(ACT.into());
            continue;
        }
        // Step-by-step approval only makes sense one action at a time.
        if !automatic {
            actions.truncate(1);
        }
        let count = actions.len();
        for (index, action) in actions.into_iter().enumerate() {
            if jpeg.is_none() && action.needs_screen() {
                return Err(BLIND_CLICK.into());
            }
            if draft && matches!(&action, Action::Key { key } if key == "enter") {
                return Err("O rascunho fica no Slack para você revisar.".into());
            }
            let terminal = action.is_terminal();
            // A conclusion in the same batch as actions was never checked against
            // the screen. Look again first.
            if terminal && index > 0 {
                log("     deferred conclusion until the next screenshot");
                trace.event("deferred", json!({"step":step,"answer":action}));
                history.push(VERIFY.into());
                break;
            }
            let approve = if !automatic && !terminal {
                let (tx, rx) = oneshot::channel();
                let mut state = shared.lock().unwrap();
                if state.generation != generation {
                    return Err("Cancelado.".into());
                }
                state.approval = Some(tx);
                Some(rx)
            } else {
                None
            };
            app.emit_to(
                "main",
                "step",
                json!({"step":step,"action":action,"usage":result.usage,"approve":approve.is_some()}),
            )
            .map_err(|e| e.to_string())?;
            if action.points() {
                mark(app, &target, &action)?
            }
            if let Action::Overlay { text } | Action::Done { text } | Action::Ask { text } = &action
            {
                desktop::card(&bar, text)?;
            } else if approve.is_some() {
                desktop::card(&bar, &desktop::description(&action))?;
            }
            if terminal {
                log(&format!(
                    "     answer {}",
                    serde_json::to_string(&action).unwrap_or_default()
                ));
                trace.event(
                    "answer",
                    json!({"step":step,"action":action,"at":landing(&target, &action)}),
                );
                if matches!(action, Action::Mark { .. }) {
                    for _ in 0..20 {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        aligned(&target)?;
                    }
                    unmark(app);
                }
                return Ok(());
            }
            if let Some(rx) = approve {
                rx.await.map_err(|_| "Cancelado.")?
            } else if action.points() {
                // Let the agent cursor reach the target before the click lands.
                tokio::time::sleep(Duration::from_millis(280)).await
            }
            aligned(&target)?;
            if let Action::Open { app: name } = &action {
                if !may_open(name, &mentions, &opened_apps) {
                    log(&format!(
                        "     blocked open {name:?}: not requested by the user"
                    ));
                    trace.event(
                        "blocked",
                        json!({"step":step,"action":action,
                        "reason":"app not mentioned by the user nor part of the task"}),
                    );
                    history.push(json!({"harness":format!(
                        "open {name} foi bloqueado: o usuário não pediu esse app. Continue no app onde a tarefa começou ({}) ou use ask para confirmar.",
                        start_app)}).to_string());
                    break;
                }
                opened_apps.push(name.to_lowercase());
                // Re-opening the app already in front changes nothing.
                if step > 1 && same_app(name, &front) {
                    log(&format!("     skipped open {name:?}: already in front"));
                    history.push(json!({"harness":format!(
                        "{name} já está em primeiro plano nesta tela. Não use open de novo; aja nele.")}).to_string());
                    continue;
                }
            }
            history.push(json!({"app":front,"acao":action}).to_string());
            if matches!(action, Action::Draw { .. } | Action::Erase { .. }) {
                place(app, &screen, &action)?;
                log(&format!(
                    "     drew {}",
                    serde_json::to_string(&action).unwrap_or_default()
                ));
                trace.event("action", json!({"step":step,"index":index,"action":action,"ok":true}));
                continue;
            }
            if let Action::ReadText {} = action {
                let handle = app.clone();
                let source = target.clone();
                let ran = std::time::Instant::now();
                let text = blocking(move || {
                    input::copy_all(&source, || {
                        handle.state::<Shared>().lock().unwrap().generation == generation
                    })
                })
                .await;
                let chars = text.as_ref().map(|t| t.chars().count()).unwrap_or(0);
                log(&format!(
                    "     did read_text from {front:?} -> {} ({} ms)",
                    match &text {
                        Ok(_) => format!("{chars} chars"),
                        Err(e) => format!("ERROR {e}"),
                    },
                    ran.elapsed().as_millis()
                ));
                trace.event(
                    "action",
                    json!({"step":step,"index":index,"action":{"kind":"read_text"},
                    "ok":text.is_ok(),"error":text.as_ref().err(),"chars":chars,
                    "preview":text.as_ref().ok().map(|t| t.chars().take(400).collect::<String>())}),
                );
                let text = text?;
                let body: String = text.chars().take(READ_LIMIT).collect();
                history.push(
                    json!({"texto_lido_de":front,"caracteres":chars,
                    "cortado":chars > READ_LIMIT,"texto":body})
                    .to_string(),
                );
                // Read the text before doing anything else with it.
                break;
            }
            if let Action::Open { app: name } = action {
                let opened = name.clone();
                let result = blocking(move || desktop::open(&name)).await;
                log(&format!("     did open {opened:?} -> {result:?}"));
                trace.event(
                    "action",
                    json!({"step":step,"index":index,"action":{"kind":"open","app":opened},
                                            "ok":result.is_ok(),"error":result.as_ref().err()}),
                );
                result?;
                // Later actions in this batch go to the app that just opened.
                let mut arrived = false;
                for attempt in 0..16 {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    let (pid, owner) = capture::front(&target);
                    if pid > 0 && (owner != front || same_app(&opened, &owner)) {
                        target.pid = pid;
                        arrived = true;
                        break;
                    }
                    // The app came forward but its window lives on another
                    // monitor or is minimized: bring it to the one the agent sees.
                    if attempt == 6 {
                        let screen = target.clone();
                        let brought = blocking(move || Ok(input::bring(&screen)))
                            .await
                            .ok()
                            .flatten();
                        log(&format!("     window of {opened:?} not on this display; brought: {brought:?}"));
                        trace.event("bring", json!({"step":step,"app":opened,"result":brought}));
                    }
                }
                if !arrived {
                    history.push(json!({"harness":format!(
                        "open {opened} rodou, mas nenhuma janela dele apareceu nesta tela. Não repita open: use ask para pedir que o usuário traga a janela para este monitor.")}).to_string());
                    break;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            bar.set_ignore_cursor_events(true)
                .map_err(|e| e.to_string())?;
            let handle = app.clone();
            let destination = target.clone();
            let label = serde_json::to_string(&action).unwrap_or_default();
            let point = landing(&target, &action);
            let ran = std::time::Instant::now();
            let result = blocking(move || {
                if handle.state::<Shared>().lock().unwrap().generation != generation {
                    return Err("Cancelado.".into());
                }
                input::execute(&destination, &action, || {
                    handle.state::<Shared>().lock().unwrap().generation == generation
                })
            })
            .await;
            let took = ran.elapsed().as_millis();
            log(&format!(
                "     did {label} pid={} -> {} ({took} ms)",
                target.pid,
                match &result {
                    Ok(()) => "ok".to_string(),
                    Err(e) => format!("ERROR {e}"),
                }
            ));
            // Let the app react, then record where focus and text ended up.
            tokio::time::sleep(Duration::from_millis(120)).await;
            let focus = blocking(|| Ok(input::focus())).await.unwrap_or_default();
            trace.event(
                "action",
                json!({"step":step,"index":index,"action":serde_json::from_str::<serde_json::Value>(&label).ok(),
                       "at":point,"pid":target.pid,"ok":result.is_ok(),"error":result.as_ref().err(),
                       "ms":took,"focus_after":focus}),
            );
            bar.set_ignore_cursor_events(false)
                .map_err(|e| e.to_string())?;
            result?;
            // A click can bring another app forward; keep typing into the right one.
            let pid = capture::front(&target).0;
            if pid > 0 {
                target.pid = pid;
            }
            tokio::time::sleep(Duration::from_millis(if index + 1 < count {
                90
            } else {
                0
            }))
            .await;
        }
        // Give the UI time to settle before the next screenshot.
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Err(format!(
        "Parei após {MAX_BATCHES} rodadas sem concluir. Confira a tela e me diga como seguir."
    ))
}
/// Hands speech heard during a running task to that task. False when no task
/// runs, so the panel starts a new one instead.
#[tauri::command]
fn steer(window: WebviewWindow, text: String) -> Result<bool, String> {
    panel(&window)?;
    let shared = window.state::<Shared>();
    let mut state = shared.lock().unwrap();
    if state.cancel.is_none() {
        return Ok(false);
    }
    state.inbox.push(text.chars().take(1000).collect());
    Ok(true)
}
/// Lets the panel add its own events (what was heard, filtered noise, local
/// commands) to the same log.
#[tauri::command]
fn trace(window: WebviewWindow, line: String) -> Result<(), String> {
    panel(&window)?;
    let line: String = line.chars().take(2000).collect();
    log(&format!("panel {}", line.replace('\n', " ")));
    Ok(())
}

#[tauri::command]
async fn run(
    context: Vec<String>,
    window: WebviewWindow,
    prompt: String,
    automatic: bool,
) -> Result<(), String> {
    panel(&window)?;
    if prompt.trim().is_empty() {
        return Err("Informe a instrução.".into());
    }
    let shared = window.state::<Shared>();
    let (tx, rx) = oneshot::channel();
    let generation = {
        let mut state = shared.lock().unwrap();
        if state.cancel.is_some() {
            return Err("Ocupado.".into());
        }

        state.cancel = Some(tx);
        state.inbox.clear();
        state.generation
    };
    let app = window.app_handle();
    let result = tokio::select! {
    biased;
    _=rx=>Err("Cancelado.".into()),
    result=async{let config=credentials::config(false).await?;agent(app,context,config,prompt,automatic,generation).await}=>result
    };
    {
        let mut state = shared.lock().unwrap();
        if state.generation == generation {
            state.cancel.take();
            state.approval.take();
        }
    }
    let _ = window.set_ignore_cursor_events(false);
    unmark(app);
    result
}
/// Ask once per launch for what the agent needs; macOS shows each prompt only while undecided.
#[cfg(target_os = "macos")]
fn request_permissions() {
    use core_foundation::{
        base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString,
    };
    std::thread::spawn(|| {
        let _ = voice::microphone_access();
    });
    if !capture::allowed() {
        core_graphics::access::ScreenCaptureAccess.request();
    }
    unsafe {
        let key = CFString::wrap_under_get_rule(accessibility_sys::kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        accessibility_sys::AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Shared::default())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let layer = overlay(app.handle());
            layer.set_ignore_cursor_events(true)?;
            let monitor = layer.primary_monitor()?.ok_or("Tela indisponível")?;
            // The initial webview may be on a Retina display with a different scale.
            let scale = monitor.scale_factor();
            let origin = monitor.position().to_logical::<f64>(scale);
            layer.set_position(origin)?;
            layer.set_size(monitor.size().to_logical::<f64>(scale))?;
            layer.set_position(origin)?;
            let bar = app.get_webview_window("main").unwrap();
            resize(&bar, false).map_err(std::io::Error::other)?;
            bar.show()?;
            bar.set_focus()?;
            #[cfg(target_os = "macos")]
            if !std::env::args().any(|arg| arg.starts_with("--")) {
                request_permissions();
            }
            #[cfg(target_os = "macos")]
            if std::env::args().any(|arg| arg == "--check-screen") {
                tauri::async_runtime::spawn(async move {
                    let allowed = unsafe { accessibility_sys::AXIsProcessTrusted() };
                    println!("Accessibility: {allowed}");
                    let result = blocking(|| {
                        let screen = capture::screens()?
                            .into_iter()
                            .next()
                            .ok_or("Monitor indisponível.")?;
                        capture::grab(screen.id, None)
                            .map(|(_, jpeg)| jpeg.starts_with(&[0xff, 0xd8]))
                    })
                    .await;
                    println!("Screen capture: {result:?}");
                    let saved = credentials::config(false).await.map(|c| !c.key.is_empty());
                    println!("Saved key: {saved:?}");
                });
            }
            // Asks the configured model for a few actions that need each action
            // kind, to confirm the schema lets it pick them. Prints only actions.
            if std::env::args().any(|arg| arg == "--probe") {
                tauri::async_runtime::spawn(async move {
                    let config = match credentials::config(false).await {
                        Ok(config) => config,
                        Err(e) => return println!("probe: {e}"),
                    };
                    let shot = blocking(|| {
                        let screen = capture::screens()?.into_iter().next().ok_or("no screen")?;
                        capture::grab(screen.id, None)
                    })
                    .await;
                    let jpeg = shot.ok().map(|(_, jpeg)| jpeg);
                    println!("probe model={} image={}", config.model, jpeg.is_some());
                    for prompt in [
                        "Aperte a tecla backspace uma vez.",
                        "Role a página para baixo.",
                        "Abra a Calculadora.",
                        "Selecione a primeira linha do texto com clique triplo e apague.",
                        "Apague todo o texto desta nota.",
                        "Leia o artigo inteiro que está aberto e me dê um resumo.",
                    ] {
                        let view = provider::Screen {
                            jpeg: jpeg.as_deref(),
                            front: "Notas",
                            window: "",
                        };
                        match provider::analyze(&config, &view, prompt, &[]).await {
                            Ok(answer) => println!("{prompt} => {}", answer.raw),
                            Err(e) => println!("{prompt} => ERROR {e}"),
                        }
                    }
                    println!("probe done");
                });
            }
            if let Some(message) = std::env::args()
                .nth(1)
                .and_then(|arg| arg.strip_prefix("--show-text=").map(String::from))
            {
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    let _ = desktop::card(&bar, &message);
                });
            }
            app.global_shortcut()
                .on_shortcut("CommandOrControl+Shift+K", |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        stop(app)
                    }
                })?;
            app.global_shortcut().on_shortcut(
                "CommandOrControl+Shift+Space",
                |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        let _ = app.emit_to("main", "voice", ());
                    }
                },
            )?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" && matches!(e, tauri::WindowEvent::Destroyed) {
                w.app_handle().exit(0)
            }
        })
        .invoke_handler(tauri::generate_handler![
            credentials::profile,
            credentials::save_profile,
            credentials::forget_profile,
            control,
            steer,
            live,
            desktop::heard,
            desktop::local,
            desktop::note,
            desktop::note_titles,
            displays,
            select_display,
            screen_access,
            share_monitor,
            run,
            trace,
            dictate
        ])
        .run(tauri::generate_context!())
        .expect("Falha ao abrir Skyfall");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promises_are_caught_but_results_are_not() {
        let done = |text: &str| Action::Done { text: text.into() };
        assert!(promise(&done("Vou abrir a Calculadora agora.")));
        assert!(promise(&done(
            "A Calculadora não estava aberta. Vou abri-la agora."
        )));
        assert!(promise(&done("I'll scroll down to find it.")));
        assert!(!promise(&done("Anotei as duas datas na nota.")));
        assert!(!promise(&done("50 − 50 = 0.")));
    }

    #[test]
    fn landing_maps_to_screen_and_image_pixels() {
        let target = Target {
            id: 1,
            pid: 7,
            x: -1920.,
            y: 0.,
            width: 1920.,
            height: 1080.,
        };
        let at = landing(&target, &Action::Click { x: 0.5, y: 0.25 });
        assert_eq!(at["screen_x"], -960.0);
        assert_eq!(at["screen_y"], 270.0);
        assert_eq!(at["image_x"], 683.0);
        assert_eq!(at["image_y"], 192.0);
        assert!(landing(
            &target,
            &Action::Key {
                key: "enter".into()
            }
        )
        .is_null());
    }

    #[test]
    fn opening_apps_needs_a_reason() {
        let mentions =
            "isso, transcreva pra mim. bota no texto resumo {\"pedido\":\"abre outra nota\"}";
        let opened = vec!["ardia".to_string()];
        assert!(may_open("Notes", mentions, &opened));
        assert!(may_open("Ardia", mentions, &opened));
        assert!(!may_open("Safari", mentions, &opened));
        assert!(!may_open("Google Chrome", mentions, &opened));
        assert!(may_open("Calculator", "abre a calculadora", &[]));
        assert!(may_open("Slack", "digita hello no slack", &[]));
    }

    #[test]
    fn log_timestamps_are_iso_utc() {
        let stamp = timestamp();
        assert_eq!(stamp.len(), 24, "{stamp}");
        assert!(
            stamp.ends_with('Z') && stamp.as_bytes()[10] == b'T',
            "{stamp}"
        );
    }
}
