const chat = "https://api.openai.com/v1/chat/completions";
const responses = "https://api.openai.com/v1/responses";
const anthropic = "https://api.anthropic.com/v1/chat/completions";
const google =
  "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";

export const models = [
  {
    provider: "GPT",
    name: "GPT-6 Luna · Recomendado",
    model: "gpt-6-luna",
    url: chat,
  },
  {
    provider: "GPT",
    name: "GPT-6.3 Astra",
    model: "gpt-6.3-astra",
    url: responses,
  },
  {
    provider: "GPT",
    name: "GPT-6.2 Sol",
    model: "gpt-6.2-sol",
    url: responses,
  },
  { provider: "GPT", name: "GPT-6.1 Terra", model: "gpt-6.1-terra", url: chat },
  {
    provider: "GPT",
    name: "GPT-5.3 Codex",
    model: "gpt-5.3-codex",
    url: responses,
  },
  {
    provider: "Claude",
    name: "Sonnet 5.5 · Recomendado",
    model: "claude-sonnet-5-5",
    url: anthropic,
  },
  {
    provider: "Claude",
    name: "Opus 5.5",
    model: "claude-opus-5-5",
    url: anthropic,
  },
  {
    provider: "Claude",
    name: "Haiku 5.5",
    model: "claude-haiku-5-5",
    url: anthropic,
  },
  {
    provider: "Claude",
    name: "Sonnet 4.6",
    model: "claude-sonnet-4-6",
    url: anthropic,
  },
  {
    provider: "Gemini",
    name: "Helium · Recomendado",
    model: "gemini-helium",
    url: google,
  },
  {
    provider: "Gemini",
    name: "4 Carbon",
    model: "gemini-4-carbon",
    url: google,
  },
  { provider: "Gemini", name: "4 Neon", model: "gemini-4-neon", url: google },
  {
    provider: "Gemini",
    name: "3.8 Flash",
    model: "gemini-3.8-flash",
    url: google,
  },
];
export const modelsFor = (provider: string) =>
  models.filter((m) => m.provider === provider);
export const findPreset = (model: string, url: string) =>
  models.find((m) => m.model === model && m.url === url);
export function shortcut(
  e: Pick<
    KeyboardEvent,
    "metaKey" | "ctrlKey" | "altKey" | "shiftKey" | "code"
  >,
) {
  if (
    !(e.metaKey || e.altKey || e.ctrlKey) ||
    !/^(Key[A-Z]|Digit[0-9]|Space|F([1-9]|1[0-2]))$/.test(e.code)
  )
    return null;
  return [
    e.metaKey && "Command",
    e.ctrlKey && "Control",
    e.altKey && "Alt",
    e.shiftKey && "Shift",
    e.code.replace(/^(Key|Digit)/, ""),
  ]
    .filter(Boolean)
    .join("+");
}
export function label(keys: string) {
  return keys
    .split("+")
    .map(
      (key) =>
        (
          ({
            Command: "⌘",
            Control: "⌃",
            Alt: "⌥",
            Shift: "⇧",
            Space: "Espaço",
          }) as Record<string, string>
        )[key] ?? key,
    )
    .join(" ");
}
