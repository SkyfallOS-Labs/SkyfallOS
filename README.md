# Skyfall

**English** · [Português](README.pt-BR.md)

A movable voice bar for macOS. Talk to it, and Skyfall opens apps, works on the display you pick, writes notes from dictation, and draws hints on a transparent overlay that lets clicks pass through.

**macOS 14+ · Tauri 2 · Rust · TypeScript · MIT**

[Download the macOS preview and read the setup instructions](https://github.com/SkyfallOS-Labs/SkyfallOS/releases/tag/v0.1.0-preview.2)

## Features

- **Hands-free loop.** Skyfall detects a pause of about 0.54 s, transcribes what you said, runs the request, and listens again.
- **Local actions first.** Opening apps or listing notes runs on your Mac with no screenshot.
- **Vision when needed.** For on-screen tasks, the agent looks at the selected display one step at a time and clicks, drags, types, or presses shortcuts.
- **Dictation mode.** Open a document and every sentence you say becomes a paragraph.
- **On-screen pointers.** The model can circle a spot and add a label to show you where something is.
- **Drawings.** The agent can leave several boxes, labels, and highlights on screen at once: an explanation next to code it wrote, a frame around the lines with a bug, a name above someone in the camera.
- **Live drawings.** A drawing can update with every phrase heard, without starting a new task: translating a conversation between two languages, live captions, or counting a word. Only phrases addressed to Skyfall run as commands while one is active. Say "limpa a tela" to remove them.
- **Steering mid-task.** Anything you say while a task runs reaches it at the next step.
- **Bring your own provider.** Any OpenAI-compatible endpoint works for vision and transcription, and keys stay in the macOS Keychain.
- **Full local trace.** Every task keeps the images sent, the raw model replies, and each action, so you can see what the agent did and why.

## Getting started

Open the settings, paste your API key, and choose **Save and listen**. Allow microphone access. The bars in the island follow your voice. Say **"Hi, can you hear me?"** and Skyfall answers on screen. That greeting doesn't need a screenshot.

Wait for the bars to go still before your next sentence. Say **"stop"** or press **⌘ ⇧ K** to interrupt. Click the microphone to resume. Click the star in the menu bar or press **⌘ ⇧ Space** to show or hide the island. Hiding it also stops listening and cancels the current task. Right-click the star to quit.

Drag the waveform to move the collapsed island. Under **Ajustes → Ilha e atalhos**, reset the position, change either shortcut or turn off launch at login. The release build in Applications enables login startup on first use. It starts hidden with the microphone off. Shortcut and login changes apply immediately.

Under **Provedor**, choose GPT, Claude, Gemini or **Outro** for a custom connection. Then choose **Modelo de IA**, including GPT-6 Luna, Codex or Claude Opus. Codex uses the OpenAI Responses API. Claude and Gemini use their Chat Completions compatibility endpoints. Each needs API access to the selected model. Voice transcription defaults to OpenAI even when using Claude or Gemini. Check the separate voice key and endpoint under **Voz e conexões avançadas**.

| You say | What happens |
| --- | --- |
| Open the calculator | Opens the app locally, no screenshot. |
| List my notes | Shows up to 12 titles from Notes. |
| Check the error in the code on screen | Sends an image of the display for analysis and shows the answer. |
| Open a text document and write down what I say | Creates a TextEdit document. Each following sentence becomes a paragraph. |
| End dictation | Keeps the document open and returns to command mode. |
| Type hello in Slack | Activates Slack and uses vision to find the message field. Check which conversation is open first. |
| Show me where the search is | The model can point to a spot with a circle and a caption. |
| Summarize the loaded comments on this video | Reads the focused page in sections and keeps short notes. |
| Highlight the first comment mentioning audio | Searches loaded text and can use browser Find to bring the match into view. |

Skyfall reads the focused document through macOS Accessibility without selecting or copying its contents. It can read image descriptions when available and use screenshots for visible artwork, video and controls. Search is literal and case-insensitive. Apps may expose only part of a document. Unloaded comments and collapsed replies still need to be loaded.

**Visual control across apps**

- Try “Drag the playhead to the middle of the timeline” or “Highlight the export button”. Drag uses the left mouse button in a straight line.
- After a local change, Skyfall can send just the changed region with surrounding controls. It can request a full view again. While waiting for a result it can sample locally for up to four seconds per wait.
- Static highlights with enough visual detail follow horizontal or vertical motion on the selected display. Skyfall samples locally about every 350 ms while tracking, even after the task ends. These samples stay out of the activity log and provider requests. A lost match hides the highlight until it returns. Low-detail targets remain fixed. Clear drawings or stop listening to end tracking.

The island asks before each model-proposed click, drag, scroll, text entry, key combination or app launch, even in **Auto** mode. Check the preview and the highlighted point. The white check allows one action. The × cancels the task. Requests expire after 60 seconds. The guard checks the foreground window again before desktop input, but content inside it can still change.

**Auto** is on by default for reading, waiting and drawing. Turn it off to review those steps too. Direct local commands such as launching an app by name and TextEdit dictation stay separate from model actions. Each visual task pauses after 20 steps. From the last ten turns, Skyfall sends the two most recent and up to three shorter excerpts matching words in the request. Open **Activity** in settings to see the history.

## Configuration

| Service | Default endpoint | Default model |
| --- | --- | --- |
| Vision | `https://api.openai.com/v1/chat/completions` | `gpt-6-luna` |
| Voice | `https://api.openai.com/v1/audio/transcriptions` | `gpt-transcribe` |

Pick a provider that supports multimodal Chat Completions with JSON responses. Transcription needs a multipart endpoint that accepts WAV and returns a `text` field. Each service has its own key. If both endpoints share an origin, voice can reuse the vision key. Plain HTTP is accepted only on loopback.

### Privacy

The app runs locally and all requests go out directly from Rust.

- The transcription provider receives audio after each detected pause, or after 45 seconds of speech.
- The vision provider receives the command, recent context, the task's actions, and one JPEG of the selected display or a crop per visual step. Skyfall's own windows are excluded from capture.
- Keys, models, and endpoints are stored in the macOS Keychain. Use **Remove saved keys** to delete them.
- While a live drawing is active, each phrase heard is sent as text to the vision provider. If the drawing follows something on screen, a JPEG of the display is sent too.
- The page reader searches locally. Each read sends up to 6,000 characters or eight matching excerpts with surrounding context to the vision provider. Later steps keep the latest excerpt and reading notes. Screenshots and request history can appear in local diagnostics.

Skyfall has no usage quota of its own. Each provider applies its own pricing, limits, and retention policy. Stopping a task can still leave already-sent calls on your bill.

### macOS permissions

In **System Settings → Privacy & Security**, allow:

| Permission | Used for |
| --- | --- |
| Microphone | Listening to you |
| Screen Recording | Sharing the display with the vision model |
| Accessibility | Clicks and keystrokes |
| Automation | Controlling TextEdit and Notes |

Check the status in **Skyfall Settings → Screen Recording**, or click **Share display via macOS** and pick a screen in the system picker. Skyfall takes a test capture, throws it away, and uses that selection for the session. On first launch it asks for Screen Recording and Accessibility; restart the app if macOS asks you to.

Without Screen Recording, the agent still works without seeing the display: it opens apps, types, and uses shortcuts in the frontmost app, but it doesn't click. If an older build is still authorized and the app shows access as pending, remove the old entry in Privacy & Security and add the installed copy of Skyfall.app.

### Displays

Under **Display for vision and answers**, choose one screen at a time. Moving the island leaves this selection unchanged. The bar and overlay can join macOS full-screen Spaces. The agent stops a task if the selected display moves or is disconnected. If the same app has windows on multiple displays, click the intended window first. Skyfall blocks keyboard input when Accessibility reports the focused window on another display. Exclusive full-screen games and protected video may restrict overlay visibility or capture. Skyfall queues up to four pending audio clips and eight transcribed commands. Stopping cancels pending requests and clears the queue.

## Development

Requirements: Node 22, pnpm 10, stable Rust, and Xcode with command line tools.

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

Build a local app bundle:

```sh
pnpm tauri build --debug --bundles app
open src-tauri/target/debug/bundle/macos/Skyfall.app
```

The default build is signed ad hoc. To keep a stable identity across local installs (so macOS keeps your permissions), sign each bundle with the same Apple Development certificate:

```sh
codesign --force --sign "Apple Development" --options runtime --timestamp=none \
  --entitlements src-tauri/Entitlements.plist \
  src-tauri/target/debug/bundle/macos/Skyfall.app
```

Checks:

```sh
pnpm typecheck
pnpm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

### Project layout

```
src/                 Web UI for the bar and settings (TypeScript, Vite)
src-tauri/src/
  main.rs            Tauri commands and the agent loop
  voice.rs           Microphone capture and pause detection
  capture/           ScreenCaptureKit display capture
  provider/          Vision and transcription API clients
  input.rs           Clicks and keystrokes via Accessibility
  desktop.rs         Apps, TextEdit and Notes automation
  credentials.rs     Keychain storage
```

## Diagnostics

Skyfall keeps a local log so you can understand what the agent did. Nothing leaves your Mac and keys are never written.

- `~/Library/Logs/Skyfall/agent.log` is the readable index: tasks, steps, actions, recognized speech, and discarded noise.
- `~/Library/Logs/Skyfall/tasks/<date>-<request>/` holds one folder per task (the 40 most recent):
  - `step-NN.jpg` is the exact image sent to the model at each step.
  - `final.jpg` is the screen after the task.
  - `events.jsonl` has one event per line: the request and context sent, the raw model reply, tokens used, each action with its real screen and image coordinates, result and timing, and the focus after the action (app, window, element role, and text preview).

The log can contain parts of what was on screen. Delete the folder whenever you like.

## Contributing

Contributions are welcome. The project follows Git Flow: branch `feature/*` off `develop` and open a pull request back into `develop`. `main` holds released versions. Please run the checks above before opening a PR.

## Author

Created by **Matheus Rodrigues** ([@MatheusRodriguesST](https://github.com/MatheusRodriguesST)).

## License

[MIT](LICENSE) © 2026 Matheus Rodrigues
