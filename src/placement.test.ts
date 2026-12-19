import assert from "node:assert/strict";
import test from "node:test";
import { captionPosition } from "./placement";

const viewport = { width: 800, height: 600 };
test("caption clears bottom and right edges", () => {
  const frame = { x: 700, y: 510, width: 98, height: 80 };
  const label = captionPosition(frame, 250, 60, viewport, [frame]);
  assert.equal(label.x + label.width, 790);
  assert.equal(label.y + label.height, 500);
});
test("stacked comments leave room at the side for the caption", () => {
  const frame = { x: 20, y: 200, width: 400, height: 80 };
  const busy = [frame, { ...frame, y: 100 }, { ...frame, y: 300 }];
  const label = captionPosition(frame, 250, 60, viewport, busy);
  assert.equal(label.x, 430);
  assert.equal(label.y, 200);
});
