import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { correction, intent } from "../src/actions";
import { contextFor } from "../src/context";

function run(program: string, args: string[]) {
  const result = spawnSync(program, args, { encoding: "utf8" });
  if (result.status !== 0) {
    throw new Error(result.error?.message || result.stdout + result.stderr);
  }
  return result.stdout;
}

const rust = run("cargo", [
  "test",
  "--offline",
  "--manifest-path",
  "src-tauri/Cargo.toml",
  "--quiet",
  "--",
  "--format=pretty",
]);
const passed = new Set(
  [...rust.matchAll(/^test (\S+) \.\.\. ok$/gm)].map((m) => m[1]),
);
const check = (...names: string[]) =>
  names.every((name) => {
    if (!passed.has(name))
      throw new Error("Missing or skipped Rust test " + name);
    return true;
  });
const turns = [
  "Choose the soundtrack",
  "Blender",
  "Calendar",
  "Mail",
  "Notes",
  "Photos",
  "Terminal",
  "Safari",
  "Messages",
  "Settings",
].map((pedido) => ({
  pedido,
  resposta: "x".repeat(1500),
}));
const selected = contextFor("Resume Blender", turns);
const prior = (prompt: string, topic: string) =>
  contextFor(prompt, turns).some((row) => JSON.parse(row).pedido === topic);
const bytes = (rows: string[]) => Buffer.byteLength(JSON.stringify(rows));
const contextBytes = bytes(selected);
const originalBytes = bytes(turns.map((turn) => JSON.stringify(turn)));

// null reserves a goal until an offline replay can demonstrate it.
const rubric: Record<string, Record<string, boolean | null>> = {
  Understanding: {
    "Recover an older Blender request": prior("Resume Blender", "Blender"),
    "Recover soundtrack from a music paraphrase": prior(
      "Return to the music",
      "Choose the soundtrack",
    ),
    "Find late matches in a long document": check(
      "page::tests::finds_late_matches_in_order_without_sending_the_document",
    ),
    "Separate comments from recommendations in a mixed page replay": null,
  },
  "Visual guidance": {
    "Track scrolling and hide lost highlights": check(
      "vision::tests::tracks_scroll_and_hides_missing_targets",
    ),
    "Map cropped highlights and drag endpoints": check(
      "vision::tests::crop_maps_both_drag_endpoints_and_highlight_size",
    ),
    "Validate overlay geometry": check("provider::tests::drawings_are_checked"),
    "Reacquire a resized target after diagonal movement": null,
  },
  "Desktop control": {
    "Route a simple app launch locally": intent("Open Blender").kind === "open",
    "Preserve a compound editing request for the agent":
      intent("Open Blender and move the cube").kind === "agent",
    "Map points on a display left of the primary": check(
      "input::mac::tests::display_to_left_uses_negative_global_coordinates",
    ),
    "Verify a timeline edit from before and after frames": null,
  },
  "Voice and steering": {
    "Split successive phrases without overlap": check(
      "voice::tests::successive_phrases_do_not_share_audio",
    ),
    "Reject steady noise and short bursts": check(
      "voice::tests::steady_noise_and_short_bursts_are_not_speech",
    ),
    "Recognize direct corrections in both languages":
      correction("Stop that") && correction("Não, espera"),
    "Recognize a polite interruption without cancelling a normal request":
      correction("Please stop that") && !correction("Please open Notes"),
  },
  "Efficiency and safeguards": {
    "Keep under half the serialized history on the ten-turn fixture":
      contextBytes < originalBytes / 2,
    "Crop local changes and preserve broad changes": check(
      "vision::tests::localized_change_crops_but_navigation_keeps_full_frame",
    ),
    "Reject invalid actions and stop batches at an answer": check(
      "provider::tests::rejects_invalid_actions",
      "provider::tests::batches_stop_at_the_answer",
    ),
    "Restrict unrelated app launches": check(
      "tests::opening_apps_needs_a_reason",
    ),
  },
};
const results = Object.values(rubric).flatMap((group) => Object.values(group));
if (results.length !== 20) throw new Error("Version 1 requires 20 checks");
const score = results.filter(Boolean).length * 5;
const snapshot = { version: 1, score, contextBytes, originalBytes, rubric };
function snapshotPath(name: string) {
  if (!/^[a-z0-9][a-z0-9_-]{0,63}$/i.test(name))
    throw new Error("Invalid snapshot name");
  return new URL("./" + name + ".json", import.meta.url);
}
const args = process.argv.slice(2);
const save = args[0] === "--save";
if (args.length && (args.length !== 2 || (!save && args[0] !== "--against"))) {
  throw new Error("Use pnpm benchmark [--save name | --against name]");
}
const baselinePath = snapshotPath(
  args[0] === "--against" ? args[1] : "baseline",
);
const baseline: typeof snapshot = JSON.parse(
  readFileSync(baselinePath, "utf8"),
);
if (baseline.version !== snapshot.version)
  throw new Error("Incompatible rubric version");
console.log(
  "Skyfall v1   " + score + "/100   baseline " + baseline.score + "/100",
);
for (const [area, group] of Object.entries(rubric)) {
  console.log(
    area + "   " + Object.values(group).filter(Boolean).length + "/4",
  );
  for (const [name, value] of Object.entries(group)) {
    const before = baseline.rubric[area]?.[name];
    if (before === undefined)
      throw new Error(
        "Rubric changed. Version the benchmark before comparing.",
      );
    if (before === true && !value) process.exitCode = 1;
    const status =
      value === before
        ? value === null
          ? "pending"
          : "miss"
        : value
          ? "gain"
          : before === true
            ? "REGRESSION"
            : "miss";
    if (!value || before !== value) console.log("  " + status + "  " + name);
  }
}
console.log(
  "History fixture   " +
    contextBytes +
    " / " +
    originalBytes +
    " bytes   baseline " +
    baseline.contextBytes,
);
console.log("Skydive   public reference only   see benchmark/README.md");
if (save && !process.exitCode) {
  writeFileSync(
    snapshotPath(args[1]),
    JSON.stringify(snapshot, null, 2) + "\n",
    { flag: "wx" },
  );
}
