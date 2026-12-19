# Skyfall

![Illustration of Skyfall highlighting a file in Finder after a voice command](docs/skyfall-desktop.webp)

**English** · [Português](README.pt-BR.md)

A voice bar that sits at the top of your main display. Talk to it, and Skyfall opens apps, works on the display you pick, writes notes from dictation, and draws hints on a transparent overlay that lets clicks pass through.

**macOS 14+ · Tauri 2 · Rust · TypeScript · MIT**

## Features

- **Hands-free loop.** Skyfall detects a pause of about 0.8 s, transcribes what you said, runs the request, and listens again.
- **Local actions first.** Opening apps or listing notes runs on your Mac with no screenshot.
- **Vision when needed.** For on-screen tasks, the agent looks at the selected display one step at a time and clicks, types, or presses shortcuts.
- **Dictation mode.** Open a document and every sentence you say becomes a paragraph.
- **On-screen pointers.** The model can circle a spot and add a label to show you where something is.
- **Bring your own provider.** Any OpenAI-compatible endpoint works for vision and transcription, and keys stay in the macOS Keychain.
- **Full local trace.** Every task keeps the images sent, the raw model replies, and each action, so you can see what the agent did and why.

## Getting started

Open the settings, paste your API key, and choose **Save and listen**. Allow microphone access. A green indicator follows your input level. Say **"Hi, can you hear me?"** and Skyfall answers on screen. That greeting doesn't need a screenshot.

Wait for the green indicator before your next sentence. Say **"stop"** or press **⌘ ⇧ K** to interrupt. Click the microphone or press **⌘ ⇧ Space** to resume.

| You say | What happens |
| --- | --- |
| Open the calculator | Opens the app locally, no screenshot. |
| List my notes | Shows up to 12 titles from Notes. |
| Check the error in the code on screen | Sends an image of the display for analysis and shows the answer. |
| Open a text document and write down what I say | Creates a TextEdit document. Each following sentence becomes a paragraph. |
| End dictation | Keeps the document open and returns to command mode. |
| Type hello in Slack | Activates Slack and uses vision to find the message field. Check which conversation is open first. |
| Show me where the search is | The model can point to a spot with a circle and a caption. |

**Auto** mode is on by default. Turn it off to review each control action the model proposes. Each visual task pauses after 12 steps. The agent gets up to ten previous requests and their results so it can resolve references in the conversation. Open **Activity** in settings to see the history.

## Configuration

| Service | Default endpoint | Default model |
| --- | --- | --- |
| Vision | `https://api.openai.com/v1/chat/completions` | `gpt-6-luna` |
| Voice | `https://api.openai.com/v1/audio/transcriptions` | `gpt-transcribe` |

Pick a provider that supports multimodal Chat Completions with JSON responses. Transcription needs a multipart endpoint that accepts WAV and returns a `text` field. Each service has its own key. If both endpoints share an origin, voice can reuse the vision key. Plain HTTP is accepted only on loopback.

### Privacy

The app runs locally and all requests go out directly from Rust.

- The transcription provider receives audio after each detected pause, or after 45 seconds of speech.
- The vision provider receives the command, recent context, the task's actions, and one JPEG of the selected display per step. Skyfall's own windows are excluded from capture.
- Keys, models, and endpoints are stored in the macOS Keychain. Use **Remove saved keys** to delete them.
- Screenshots and history stay in memory.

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

The bar uses Liquid Glass where supported and the HUD material on older systems. Under **Display for vision and answers**, choose one screen at a time; the bar stays on the main display. The agent stops a task if the selected display moves or is disconnected. Skyfall queues up to four pending audio clips and eight transcribed commands. Stopping cancels pending requests and clears the queue.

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
