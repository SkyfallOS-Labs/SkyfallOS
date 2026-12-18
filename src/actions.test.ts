import test from "node:test";
import assert from "node:assert/strict";
import { correction, describe, filler, intent } from "./actions";
test("approval identifies text and shortcut", () => {
  assert.equal(describe({ kind: "type", text: "Olá!" }), "Digitar “Olá!”");
  assert.equal(describe({ kind: "key", key: "cmd+f" }), "Pressionar cmd+f");
});
test("scroll direction matches macOS", () => {
  assert.equal(describe({ kind: "scroll", delta: -2 }), "Rolar para baixo");
  assert.equal(describe({ kind: "scroll", delta: 2 }), "Rolar para cima");
});
test("overlay commands bypass vision in Portuguese and English", () => {
  for (const prompt of [
    "type hello on the screen",
    "Escreva “hello” na tela.",
    "mostre hello na tela com fundo preto",
  ]) {
    assert.deepEqual(intent(prompt), { kind: "overlay", text: "hello" });
  }
});
test("dictation and app commands stay distinct", () => {
  assert.equal(
    intent("Abra o bloco de nota e anote o que eu vou falar").kind,
    "note",
  );
  assert.equal(intent("Fim do ditado.").kind, "end");
  assert.deepEqual(intent("Abra o Slack"), { kind: "open", app: "Slack" });
  assert.equal(intent("digite hello no Slack").kind, "agent");
});
test("brief greetings get a visible answer without screen access", () => {
  for (const message of [
    "Hello, can you hear me?",
    "Are you hear me?",
    "Hi!",
    "Oi, você está me ouvindo?",
    "Olá",
  ]) {
    assert.equal(intent(message).kind, "overlay");
  }
  assert.equal(
    intent("Hello, can you check the code on my screen?").kind,
    "agent",
  );
});
test("list notes is distinct from dictation", () => {
  for (const s of [
    "Make a list of my notes",
    "Liste minhas notas",
    "Mostre as minhas notas.",
  ])
    assert.equal(intent(s).kind, "notes");
});
test("natural requests launch apps without a screenshot", () => {
  for (const prompt of [
    "Você pode abrir a calculadora?",
    "Skyfall, abre o aplicativo Calculadora pra mim.",
    "Can you open Calculator for me?",
  ]) {
    assert.deepEqual(intent(prompt), { kind: "open", app: "Calculator" });
  }
  assert.equal(intent("Abra o Slack e escreva oi").kind, "agent");
});

test("thanks and acknowledgements do not become tasks", () => {
  for (const text of [
    "Okay. Thank you. Thank you.",
    "Obrigado!",
    "Valeu, Skyfall",
    "Tá bom",
  ])
    assert.ok(filler(text), text);
  for (const text of [
    "Cadê o resumo?",
    "Obrigado, agora abre o Slack",
    "ok abre a calculadora",
  ])
    assert.ok(!filler(text), text);
});

test("spoken corrections are recognized", () => {
  for (const text of [
    "Não, não precisa abrir esse vídeo.",
    "Espera, volta",
    "No, scroll instead",
    "Para.",
  ])
    assert.ok(correction(text), text);
  for (const text of ["Nota nova", "Scrolla um pouco", "Abre o YouTube"])
    assert.ok(!correction(text), text);
});

test("trailing filler words are not part of an app name", () => {
  assert.deepEqual(intent("Abre o YouTube então."), {
    kind: "open",
    app: "YouTube",
  });
  assert.deepEqual(intent("Abre a calculadora agora, por favor"), {
    kind: "open",
    app: "Calculator",
  });
});
