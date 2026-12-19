# Skyfall offline benchmark · v1

Run `pnpm benchmark` on macOS with the project's dependencies installed and Cargo dependencies cached. No API key, provider calls, microphone, desktop control or Skydive installation is needed. The runner uses local TypeScript fixtures and the project's non-ignored Rust tests with Cargo offline.

- `pnpm benchmark` compares with the original [baseline](baseline.json).
- `pnpm benchmark --save before-drag` saves a new JSON snapshot here after a clean comparison. Existing files are protected.
- `pnpm benchmark --against before-drag` compares against that named snapshot. A lost pass exits nonzero even if another check improves. Build failures and missing tests invalidate the run.

## What the score means

Each of the 20 goals earns five points for passing. A miss has a failing scenario. A pending goal needs a reproducible offline test. Both earn zero. The initial working tree on December 18, 2026 scored **75/100** with 15 passes, two misses and three pending goals. This measures engineering coverage. It cannot establish task success rates, model reasoning, latency or cost.

Keep the same goals and weights for v1. Replace a pending value in [the runner](run.ts) with its executable check when a fixture is available. Preserve the original snapshot. Start a new version if changing a goal, weight or fixture.

## Theoretical comparison

[OpenAI's Skydive announcement](https://community.openai.com/t/meet-skydive-use-your-computer-at-the-speed-of-thought/1431315) describes user-facing behavior. We have no results from running these checks on Skydive, so its score remains unknown.

| Area | Skydive public reference | Skyfall baseline evidence | Next test |
| --- | --- | --- | --- |
| Understanding | Spoken and typed requests across apps | 2/4 · Earlier Blender context and long-document retrieval | Recover a soundtrack request from “music” and separate comments from recommendations |
| Visual guidance | On-screen annotations | 3/4 · Scroll tracking, geometry and cropped coordinates | Recover a target after resizing and diagonal movement |
| Desktop control | Cross-app navigation, clicking and typing | 3/4 · Local launch, compound request routing and multi-display coordinates | Verify the edited timeline against a target frame |
| Voice and steering | Interruptions and mid-task feedback | 3/4 · Phrase separation, noise filtering and direct correction | Recognize “Please stop that” |
| Efficiency and safeguards | Manual takeover and session termination | 4/4 · Context size, cropping and action validation | Measure actual takeover time separately |

The history fixture compares UTF-8 bytes for the selected context with all ten synthetic turns. The initial result was 3,538 versus 15,462 bytes. This excludes instructions, screenshots and model output. It is a proxy for text volume only.
