import test from "node:test";
import assert from "node:assert/strict";
import { contextFor } from "./context";

test("keep follow-ups and recover relevant earlier turns in order", () => {
  const turns = ["Blender", "email", "Vídeo", "editor", "render"].map(
    (pedido) => ({ pedido, resposta: "" }),
  );
  const selected = contextFor("vídeo no blender", turns).map(
    (item) => JSON.parse(item).pedido,
  );
  assert.deepEqual(selected, ["Blender", "Vídeo", "editor", "render"]);
  assert.equal(contextFor("again", turns).length, 2);
  assert.equal(contextFor("again", []).length, 0);
});
