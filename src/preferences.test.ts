import test from "node:test";
import assert from "node:assert/strict";
import { shortcut, label, models, modelsFor, findPreset } from "./preferences";

test("shortcut recording requires a modifier and normalizes keyboard codes", () => {
  const e = {
    metaKey: true,
    shiftKey: true,
    altKey: false,
    ctrlKey: false,
    code: "Space",
  };
  assert.equal(label(shortcut(e)!), "⌘ ⇧ Espaço");
  assert.equal(shortcut({ ...e, metaKey: false }), null);
  assert.equal(shortcut({ ...e, code: "KeyK" }), "Command+Shift+K");
});
test("model presets use TLS and distinct model IDs", () => {
  assert.equal(new Set(models.map((m) => m.model)).size, models.length);
  for (const m of models) assert.equal(new URL(m.url).protocol, "https:");
});
test("each provider starts with a single recommendation and restores by endpoint", () => {
  for (const name of ["GPT", "Claude", "Gemini"]) {
    const choices = modelsFor(name);
    assert.ok(choices.length >= 3);
    assert.match(choices[0].name, /Recomendado/);
    assert.equal(
      choices.filter((m) => m.name.includes("Recomendado")).length,
      1,
    );
    for (const choice of choices) {
      assert.equal(findPreset(choice.model, choice.url), choice);
      assert.equal(
        findPreset(choice.model, "https://example.org/v1"),
        undefined,
      );
    }
  }
  assert.ok(
    modelsFor("Claude").some(
      (m) =>
        m.model === "claude-opus-5-5" &&
        new URL(m.url).hostname === "api.anthropic.com",
    ),
  );
  assert.deepEqual(modelsFor("custom"), []);
});
