import { island, stopHint } from "./island";
import { models, modelsFor, findPreset } from "./preferences";
import "./style.css";
import { contextFor, type Turn } from "./context";
import { captionPosition } from "./placement";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  createIcons,
  Settings,
  Mic,
  MicOff,
  Check,
  X,
  KeyRound,
  Monitor,
  Sparkles,
  Plug,
  History,
  Keyboard,
  Eye,
  EyeOff,
  Power,
  ShieldCheck,
  ScreenShare,
  Trash2,
} from "lucide";
import { intent, describe, filler, correction, type Action } from "./actions";
const el = (id: string) => document.getElementById(id)!;
const field = (id: string) => el(id) as HTMLInputElement;
const control = (action: string) => invoke("control", { action });
const trace = (line: string) => void invoke("trace", { line }).catch(() => {});
type Mark = { x: number; y: number; text: string };
type Drawing = {
  id: string;
  style: "card" | "label" | "highlight";
  x: number;
  y: number;
  w: number;
  h: number;
  text: string;
};
type Step = { action: Action; approvalId: number | null; usage?: number };

if (location.search === "?overlay") {
  const pointer = el("pointer");
  const card = document.createElement("div");
  card.id = "card";
  card.hidden = true;
  const heard = document.createElement("div");
  heard.id = "heard";
  heard.hidden = true;
  const layer = document.createElement("div");
  layer.id = "drawings";
  document.body.replaceChildren(layer, pointer, heard, card);
  const drawings = new Map<string, HTMLElement>();
  void listen<Drawing>("draw", ({ payload: d }) => {
    let node = drawings.get(d.id);
    if (!node) {
      node = document.createElement("div");
      node.append(document.createElement("span"));
      layer.append(node);
      drawings.set(d.id, node);
    }
    node.className = "drawing " + d.style;
    const text = node.firstElementChild as HTMLElement;
    if (text.textContent !== d.text) {
      text.textContent = d.text;
      // A soft pulse marks each live update.
      node.classList.remove("fresh");
      void node.offsetWidth;
      node.classList.add("fresh");
    }
    text.hidden = !d.text;
    Object.assign(node.style, {
      left: d.x + "px",
      top: d.y + "px",
      width: d.w + "px",
      height: d.h + "px",
    });
    text.style.removeProperty("left");
    text.style.removeProperty("top");
    place();
  });
  void listen<string>("erase", ({ payload: id }) => {
    for (const [key, node] of drawings) {
      if (id && key !== id) continue;
      node.remove();
      drawings.delete(key);
    }
    place();
  });
  window.addEventListener("resize", place);
  let fade = 0;
  void listen<string>("heard", ({ payload }) => {
    heard.textContent = "“" + payload + "”";
    heard.hidden = false;
    window.clearTimeout(fade);
    fade = window.setTimeout(() => (heard.hidden = true), 4000);
  });
  let timeout = 0;
  // Places the card where it covers nothing Skyfall drew or pointed at.
  function place() {
    // Use destination coordinates, even during the entry and move animations.
    const frames = [...drawings.values()].map((node) => ({
      x: parseFloat(node.style.left),
      y: parseFloat(node.style.top),
      width: node.offsetWidth,
      height: node.offsetHeight,
    }));
    const occupied = [...frames];
    [...drawings.values()].forEach((node, index) => {
      const caption = node.firstElementChild as HTMLElement;
      if (caption.hidden || !node.classList.contains("highlight")) return;
      const frame = frames[index];
      const spot = captionPosition(
        frame,
        caption.offsetWidth,
        caption.offsetHeight,
        { width: innerWidth, height: innerHeight },
        occupied,
      );
      caption.style.left = spot.x - frame.x - node.clientLeft + "px";
      caption.style.top = spot.y - frame.y - node.clientTop + "px";
      occupied.push(spot);
    });
    if (card.hidden) return;
    const w = card.offsetWidth;
    const h = card.offsetHeight;
    const margin = 32;
    const top = 106;
    const spots = [
      { x: (innerWidth - w) / 2, y: top },
      { x: (innerWidth - w) / 2, y: innerHeight - h - 72 },
      { x: innerWidth - w - margin, y: top },
      { x: margin, y: top },
      { x: innerWidth - w - margin, y: innerHeight - h - 72 },
      { x: margin, y: innerHeight - h - 72 },
    ];
    const busy = occupied.map((r) => new DOMRect(r.x, r.y, r.width, r.height));
    if (!pointer.hidden) busy.push(pointer.getBoundingClientRect());
    const covered = (s: { x: number; y: number }) =>
      busy.reduce((sum, r) => {
        const dx = Math.min(s.x + w, r.right + 12) - Math.max(s.x, r.left - 12);
        const dy = Math.min(s.y + h, r.bottom + 12) - Math.max(s.y, r.top - 12);
        return sum + (dx > 0 && dy > 0 ? dx * dy : 0);
      }, 0);
    // The first free spot wins; otherwise the least covered one.
    const best = spots.reduce((a, b) => (covered(b) < covered(a) ? b : a));
    card.style.left = Math.max(margin, best.x) + "px";
    card.style.top = Math.max(top, best.y) + "px";
  }
  // Short answers read big; long ones shrink until they fit on screen.
  function fit(text: string) {
    const lines = text.split("\n").length;
    const size =
      text.length <= 60
        ? 28
        : text.length <= 160
          ? 23
          : text.length <= 420
            ? 19
            : 16;
    const width = text.length <= 160 ? 640 : text.length <= 420 ? 720 : 820;
    card.style.maxWidth = `min(${width}px, 86vw)`;
    card.classList.toggle("center", lines === 1 && text.length <= 160);
    for (let px = size; px >= 13; px--) {
      card.style.fontSize = px + "px";
      if (card.scrollHeight <= innerHeight * 0.72) break;
    }
  }
  let reviewing = false;
  void listen<{ id: number; message: string }>(
    "review",
    ({ payload: { id, message } }) => {
      reviewing = true;
      window.clearTimeout(timeout);
      pointer.hidden = true;
      card.classList.remove("leaving");
      card.textContent = message;
      card.hidden = false;
      fit(message);
      place();
      const fits =
        card.scrollHeight <= card.clientHeight &&
        card.scrollWidth <= card.clientWidth &&
        card.offsetTop + card.offsetHeight <= innerHeight &&
        card.offsetLeft + card.offsetWidth <= innerWidth;
      void invoke("review_rendered", { id, fits });
    },
  );
  void listen("review-end", () => {
    if (!reviewing) return;
    reviewing = false;
    pointer.hidden = card.hidden = true;
  });
  void listen<string>("card", ({ payload }) => {
    if (reviewing) return;
    pointer.hidden = true;
    window.clearTimeout(timeout);
    // The whole answer is laid out at once, so the card never grows or jumps;
    // words fade in quickly in reading order.
    const words = payload.split(/(\s+)/);
    const count = words.filter((w) => w.trim()).length;
    const step = Math.min(45, 1100 / Math.max(1, count));
    let index = 0;
    card.classList.remove("leaving");
    card.replaceChildren(
      ...words.map((word) => {
        if (!word.trim()) return document.createTextNode(word);
        const span = document.createElement("span");
        span.className = "w";
        span.textContent = word;
        span.style.animationDelay = index++ * step + "ms";
        return span;
      }),
    );
    // Restart the entrance animation for each new answer.
    card.style.animation = "none";
    card.hidden = false;
    fit(payload);
    place();
    void card.offsetWidth;
    card.style.animation = "";
    timeout = window.setTimeout(
      () => {
        card.classList.add("leaving");
        timeout = window.setTimeout(() => (card.hidden = true), 180);
      },
      Math.max(15000, payload.length * 120),
    );
  });
  void listen("unmark", () => (pointer.hidden = true));
  void listen<Mark>("mark", ({ payload: { x, y, text } }) => {
    if (pointer.hidden) {
      // Enter from the top center, then glide to each new target.
      pointer.style.transition = "none";
      pointer.style.left = innerWidth / 2 + "px";
      pointer.style.top = "60px";
      pointer.hidden = false;
      void pointer.offsetWidth;
      pointer.style.transition = "";
    }
    pointer.style.left = x + "px";
    pointer.style.top = y + "px";
    const label = pointer.querySelector("span")!;
    label.textContent = text || "Skyfall";
    const low = y > innerHeight - 145;
    const right = x > innerWidth - 290;
    label.style.top = low ? "auto" : "26px";
    label.style.bottom = low ? "26px" : "auto";
    label.style.left = right ? "auto" : "26px";
    label.style.right = right ? "26px" : "auto";
    pointer.hidden = false;
    place();
  });
} else {
  createIcons({
    icons: {
      Settings,
      Mic,
      MicOff,
      Check,
      X,
      KeyRound,
      Monitor,
      Sparkles,
      Plug,
      History,
      Keyboard,
      Eye,
      EyeOff,
      Power,
      ShieldCheck,
      ScreenShare,
      Trash2,
    },
  });
  for (const button of document.querySelectorAll<HTMLButtonElement>(
    ".reveal",
  )) {
    button.onclick = () => {
      const input = field(button.dataset.for!);
      const show = input.type === "password";
      input.type = show ? "text" : "password";
      button.setAttribute("aria-pressed", String(show));
    };
  }
  panel();
}
function panel() {
  let version = 0;
  let continuous = false;
  const pending: string[] = [];
  // Speech handed to the running task; what it never read is queued after it.
  let steered: string[] = [];
  let heardInTask: string[] = [];
  let hold: ReturnType<typeof setTimeout> | undefined;
  // Drawings that update with each phrase (translation, captions, counters).
  let live = 0;
  let transcribing = false;
  let note: string | null = null;
  const context: Turn[] = [];
  let mode: "idle" | "listening" | "transcribing" | "running" = "idle";
  function status(message: unknown) {
    el("status").textContent = String(message);
    el("status").title = String(message);
    const item = document.createElement("li");
    item.textContent = String(message);
    el("history").prepend(item);
  }
  const signal = el("signal");
  const bars = Array.from({ length: 11 }, (_, i) => {
    const bar = document.createElement("i");
    bar.style.setProperty("--i", String(i));
    signal.append(bar);
    return bar;
  });
  function change(next: typeof mode) {
    mode = next;
    document.body.dataset.mode = next;
    const label = {
      idle: "Pausado",
      listening: "Ouvindo",
      transcribing: "Ouvindo e transcrevendo",
      running: "Ouvindo e executando",
    }[next];
    signal.setAttribute("aria-label", label);
    signal.title = label;
    el("mic").title = next === "idle" ? "Conversar" : "Parar · " + stopHint();
    if (next === "idle") review(null);
    bars.forEach((bar) => (bar.style.height = ""));
  }
  function drawer(open = false) {
    document.querySelector("main")?.classList.remove("arriving", "moving");
    el("drawer").hidden = !open;
    void control(open ? "expand" : "collapse").catch(status);
  }
  function reply(text: string) {
    return invoke("local", {
      action: { kind: "overlay", text: text.slice(0, 500) },
    });
  }
  function fail(error: unknown) {
    continuous = false;
    const message = String(error);
    status(message);
    if (el("drawer").hidden) void reply(message).catch(status);
  }
  el("quit").onclick = () => control("quit");
  void island(status).catch((error) => {
    status(error);
    void control("ready");
  });
  el("hide").onclick = () => control("hide");
  const preset = el("preset") as HTMLSelectElement;
  const provider = el("provider") as HTMLSelectElement;
  provider.replaceChildren(
    ...Array.from(
      new Set(models.map((m) => m.provider)),
      (name) => new Option(name, name),
    ),
    new Option("Outro", "custom"),
  );
  function selectProvider(value: string) {
    provider.value = value;
    el("modelField").hidden = value === "custom";
    preset.replaceChildren(
      ...modelsFor(value).map((m) => new Option(m.name, m.model)),
    );
  }
  provider.onchange = () => {
    selectProvider(provider.value);
    applyPreset();
  };
  function modelHint() {
    const remote = models.find((m) => m.model === preset.value);
    const other = remote && !remote.url.startsWith("https://api.openai.com/");
    el("providerHint").textContent = other
      ? "A voz usa outra conexão. Confira a chave de transcrição em Voz e conexões avançadas."
      : remote
        ? "Visão e voz podem usar a mesma chave OpenAI."
        : "Configure os modelos e endpoints em Voz e conexões avançadas.";
  }
  preset.onchange = applyPreset;
  function applyPreset() {
    const next = models.find((m) => m.model === preset.value);
    if (next) {
      let origin = "";
      try {
        origin = new URL(field("url").value).origin;
      } catch {
        /* incomplete custom URL */
      }
      if (new URL(next.url).origin !== origin) {
        field("key").value = "";
        field("key").placeholder = "Informe a chave do provedor";
        el("keyState").textContent =
          "A chave anterior não será enviada a este provedor.";
      }
      field("url").value = next.url;
      field("model").value = next.model;
    }
    (el("connections") as HTMLDetailsElement).open =
      !next || !next.url.startsWith("https://api.openai.com/");
    modelHint();
  }
  const display = el("display") as HTMLSelectElement;
  type Profile = {
    url: string;
    model: string;
    speechUrl: string;
    speechModel: string;
    saved: boolean;
    speechSaved: boolean;
  };
  let configured = false;
  async function restore() {
    const profile = await invoke<Profile | null>("profile");
    configured = !!profile;
    el("forget").hidden = !profile;
    el("keyState").textContent = profile?.saved
      ? "✓ Chave salva nas Chaves do macOS. Não precisa colar de novo."
      : "Nenhuma chave salva ainda.";
    el("keyState").dataset.saved = String(!!profile?.saved);
    el("keyChip").textContent = profile?.saved ? "Chave salva" : "Sem chave";
    el("keyChip").dataset.ok = String(!!profile?.saved);
    field("key").placeholder = profile?.saved
      ? "Salva nas Chaves · digite para substituir"
      : "Cole sua chave aqui";
    field("speechKey").placeholder = profile?.speechSaved
      ? "Chave de voz salva"
      : "Usar a mesma chave na mesma origem";
    if (profile) {
      for (const id of ["url", "model", "speechUrl", "speechModel"] as const)
        field(id).value = profile[id];
    }
    const selected = findPreset(field("model").value, field("url").value);
    selectProvider(selected?.provider ?? "custom");
    if (selected) preset.value = selected.model;
    else (el("connections") as HTMLDetailsElement).open = true;
    modelHint();
  }
  const ready = restore().catch(status);
  el("forget").onclick = async () => {
    try {
      await invoke("forget_profile");
      const login = field("login").checked;
      (el("prefs") as HTMLFormElement).reset();
      field("login").checked = login;
      await restore();
      status("Chaves removidas.");
    } catch (e) {
      status(e);
    }
  };
  el("share").onclick = async () => {
    field("share").disabled = true;
    try {
      const id = await invoke<number>("share_monitor");
      await loadDisplays();
      display.value = String(id);
      status("Captura local verificada. Clique em Salvar e ouvir.");
    } catch (e) {
      status(e);
    } finally {
      field("share").disabled = false;
    }
  };
  async function checkScreen(request = false) {
    const allowed = await invoke<boolean>("screen_access", { request });
    const label = allowed
      ? "Gravação liberada"
      : request
        ? "Pendente · reabra o app"
        : "Solicitar acesso";
    el("permission").querySelector("span")!.textContent = label;
    el("permission").title = allowed
      ? "Gravação de Tela liberada"
      : "Gravação de Tela · " + label;
    field("permission").disabled = allowed;
    el("screenChip").textContent = allowed ? "Tela liberada" : "Sem tela";
    el("screenChip").dataset.ok = String(allowed);
  }
  el("permission").onclick = () => checkScreen(true).catch(status);
  async function loadDisplays() {
    void checkScreen().catch(status);
    const screens =
      await invoke<{ id: number; width: number; height: number }[]>("displays");
    const previous = display.value;
    display.replaceChildren(
      ...screens.map(
        (screen, index) =>
          new Option(
            (index === 0 ? "Principal" : "Tela " + (index + 1)) +
              " · " +
              screen.width +
              " × " +
              screen.height,
            String(screen.id),
          ),
      ),
    );
    if (previous) display.value = previous;
  }
  el("settings").onclick = async () => {
    if (continuous || mode !== "idle") await control("stop");
    await control("clear");
    drawer(el("drawer").hidden);
    if (!el("drawer").hidden) await loadDisplays().catch(status);
  };
  el("prefs").onsubmit = async (e) => {
    e.preventDefault();
    try {
      if (!display.value) throw Error("Escolha um monitor conectado.");
      await invoke("select_display", { id: Number(display.value) });
      await ready;
      await invoke("save_profile", {
        settings: { vision: config(), speech: config(true) },
      });
      field("key").value = "";
      field("speechKey").value = "";
      await restore();
      drawer();
      void voice();
    } catch (e) {
      fail(e);
    }
  };
  for (const [name, key] of [
    ["url", "key"],
    ["speechUrl", "speechKey"],
  ]) {
    field(name).oninput = () => (field(key).value = "");
  }
  for (const id of ["url", "model"])
    field(id).addEventListener("input", () => {
      selectProvider("custom");
      modelHint();
    });
  function config(speech = false) {
    const endpoint = field(speech ? "speechUrl" : "url").value.trim();
    const model = field(speech ? "speechModel" : "model").value.trim();
    return {
      endpoint,
      model,
      key: field(speech ? "speechKey" : "key").value.trim(),
    };
  }
  // Each turn keeps the request and what Skyfall answered, so follow-ups like
  // "resume o que você leu" have something to refer to.
  let answer = "";
  function remember(pedido: string, resposta: string | null, erro?: string) {
    context.push({ pedido, resposta: (resposta ?? "").slice(0, 1500), erro });
    if (context.length > 10) context.shift();
  }
  async function openLocally(app: string) {
    try {
      await invoke("local", { action: { kind: "open", app } });
      return true;
    } catch (e) {
      trace("local open failed, handing to agent: " + String(e));
      return false;
    }
  }
  async function run(prompt: string, id: number) {
    change("running");
    answer = "";
    steered = [];
    heardInTask = [];
    const command = intent(prompt);
    trace(
      command.kind === "agent"
        ? "queued for agent: " + prompt
        : "local " + JSON.stringify(command) + " for: " + prompt,
    );
    try {
      if (id !== version) return;
      if (command.kind === "end") {
        note = null;
        status("Ditado encerrado");
        await reply("Ditado encerrado");
      } else if (note || command.kind === "note") {
        const text = note ? prompt : "";
        const name = await invoke<string>("note", { document: note, text });
        if (id !== version) return;
        note = name;
        await reply(
          text
            ? "Anotado · " + text
            : "Nota aberta · diga “fim do ditado” para concluir",
        );
        status(
          text
            ? "Anotado · " + text
            : "Nota aberta · diga “fim do ditado” para concluir",
        );
      } else if (command.kind === "notes") {
        const titles = await invoke<string[]>("note_titles");
        if (id !== version) return;
        const text = titles.length
          ? titles.map((name, i) => i + 1 + ". " + name.slice(0, 35)).join("\n")
          : "Nenhuma nota encontrada.";
        await reply(text);
        status("Notas · " + titles.length);
      } else if (command.kind === "clear") {
        await control("clear");
        status("Tela limpa");
      } else if (command.kind === "overlay") {
        await invoke("local", { action: command });
        status(command.text);
      } else if (command.kind === "open" && (await openLocally(command.app))) {
        status(describe(command));
      } else {
        // Also reached when a local "open" fails: the name may be a browser
        // tab or a website, which the agent can handle on screen.
        status("Analisando o monitor…");

        if (
          /\bslack\b/i.test(prompt) &&
          /\b(digit[ae]|escrev[ae]|type|write)\b/i.test(prompt)
        ) {
          await invoke("local", { action: { kind: "open", app: "Slack" } });
          await new Promise((resolve) => setTimeout(resolve, 800));
          if (id !== version) return;
        }
        await invoke("run", {
          prompt,
          context: contextFor(prompt, context),

          automatic: field("auto").checked,
        });
      }
      if (id === version)
        remember(
          [prompt, ...heardInTask].join(" "),
          answer || el("status").textContent,
        );
    } catch (e) {
      if (id === version) {
        remember([prompt, ...heardInTask].join(" "), "", String(e));
        trace("failed: " + String(e));
        status(e);
        // A cancelled task makes way for the next answer; saying so would
        // only flash over it.
        if (!/^Cancelad[oa]/.test(String(e)))
          await reply(String(e)).catch(status);
      }
    } finally {
      // Said too late for the task to read: run it next.
      pending.unshift(...steered);
      steered = [];
      if (id === version) {
        review(null);
        change(transcribing ? "transcribing" : "listening");
      }
    }
  }
  let reviewId: number | null = null;
  function review(id: number | null) {
    reviewId = id;
    el("review").hidden = id === null;
    field("approve").disabled = true;
    if (id === null) return;
    // Let the target settle and avoid carrying a double click into the next step.
    window.setTimeout(() => {
      if (reviewId === id) field("approve").disabled = false;
    }, 600);
  }
  function decide(event: MouseEvent, allow: boolean) {
    if (!event.isTrusted || reviewId === null) return;
    const id = reviewId;
    review(null);
    status(allow ? "Executando…" : "Ação recusada.");
    void invoke("decide", { id, allow }).catch(status);
  }
  el("approve").onclick = (event) => decide(event, true);
  el("deny").onclick = (event) => decide(event, false);

  // Act only on the whole request. A short pause splits one sentence into two
  // clips; running the first half alone gives an answer that the second half
  // then replaces. So wait while more speech is still arriving: the user is
  // talking again, or another clip is being transcribed. The transcriber also
  // marks a phrase cut off mid-sentence with "...", which earns a longer wait.
  let lastVoice = 0;
  let noise = 0;
  let settling = 0;
  function schedule(id: number) {
    clearTimeout(hold);
    const last = pending[pending.length - 1] ?? "";
    const cut = /(\.\.\.|…)$/.test(last.trim());
    settling ||= performance.now();
    const check = () => {
      if (id !== version) return;
      const now = performance.now();
      // A clip ends after ~540 ms of quiet, so 650 ms of quiet means no clip is
      // still being recorded. Never wait more than 6 s in total.
      const more = transcribing || now - lastVoice < 650;
      if (more && now - settling < 6000) {
        hold = setTimeout(check, 150);
        return;
      }
      settling = 0;
      void drain(id);
    };
    hold = setTimeout(check, cut ? 1600 : 35);
  }
  async function drain(id: number) {
    if (mode === "running") return;
    clearTimeout(hold);
    while (id === version && continuous && pending.length) {
      // Phrases spoken while the last task ran belong to one instruction.
      const prompt = pending.splice(0).join(" ");
      status(prompt);
      await run(prompt, id);
    }
  }
  async function voice() {
    if (continuous) {
      await control("stop");
      return;
    }
    if (!el("drawer").hidden) return;
    const id = ++version;
    const transcripts = new Channel<string>();
    transcripts.onmessage = (message) => {
      if (!continuous || id !== version) return;
      const text = message.trim();
      if (!text) return;
      if (/^(?:parar|pare|stop|encerrar conversa)[.!?]?$/i.test(text)) {
        trace("stop by voice");
        void control("stop");
        return;
      }
      if (pending.length >= 8) {
        status("Fila cheia. Repita o último comando.");
        void reply("Fila cheia. Repita o último comando.").catch(status);
        return;
      }
      void invoke("heard", { text }).catch(status);
      // With live drawings, phrases are conversation to translate or count;
      // only requests to Skyfall itself go on to run as commands.
      if (live) {
        void invoke<boolean>("live", { text })
          .then((command) => {
            if (command) handle(text, id);
          })
          .catch(status);
        return;
      }
      handle(text, id);
    };
    function handle(text: string, id: number) {
      // Thanks and acknowledgements end a turn; they should not start a task
      // whose reply would replace the answer still being read.
      if (filler(text)) {
        trace("ignored acknowledgement: " + text);
        return;
      }
      // "Não, não abre esse vídeo" while a task runs is a correction: stop the
      // task and run the new instruction instead of queueing behind it.
      if (mode === "running" && correction(text)) {
        trace("correction cancels running task: " + text);
        void control("cancel");
      } else if (mode === "running") {
        // Anything else said mid-task is guidance for that task ("use o
        // terminal", "é Python"): it reads it at its next step.
        steered.push(text);
        void invoke<boolean>("steer", { text })
          .then((accepted) => {
            if (accepted) {
              trace("steering running task: " + text);
              return;
            }
            const index = steered.indexOf(text);
            if (index >= 0) steered.splice(index, 1);
            pending.push(text);
            schedule(id);
          })
          .catch(status);
        return;
      }
      pending.push(text);
      schedule(id);
    }
    try {
      await ready;
      if (id !== version) return;
      if (!configured) {
        drawer(true);
        await loadDisplays();
        status("Salve sua chave para iniciar.");
        return;
      }
      continuous = true;
      change("listening");
      await invoke("dictate", { transcripts });
    } catch (e) {
      if (id !== version) return;
      if (continuous) await control("stop");
      fail(e);
    }
  }
  el("mic").onclick = voice;

  void listen<boolean>("transcribing", ({ payload }) => {
    if (!continuous) return;
    transcribing = payload;
    if (mode !== "running") change(payload ? "transcribing" : "listening");
  });
  void listen<number>("live", ({ payload }) => (live = payload));
  void listen<string>("consumed", ({ payload }) => {
    const index = steered.indexOf(payload);
    if (index >= 0) steered.splice(index, 1);
    heardInTask.push(payload);
  });
  void listen("stopped", () => {
    version++;
    clearTimeout(hold);
    settling = 0;
    steered = [];
    pending.length = 0;
    transcribing = false;
    continuous = false;
    note = null;
    change("idle");
    status("Conversa pausada · clique no microfone para retomar");
  });
  void listen<number>("level", (e) => {
    if (!continuous) return;
    // Same rule as the recorder: speech stands out from the room's steady
    // noise (fans, music) and is above a fixed floor (peak 240 of 32768).
    if (e.payload >= Math.max(noise * 2.5, 240 / 32768))
      lastVoice = performance.now();
    noise = noise * 0.98 + e.payload * 0.02;
    const volume = Math.min(1, Math.sqrt(e.payload) * 2.8);
    bars.forEach((bar, i) => {
      const shape = 1 - Math.abs(i - 5) / 7;
      bar.style.height =
        3 +
        volume * shape * (14 + 7 * Math.sin(i + performance.now() / 120)) +
        "px";
    });
  });
  void listen<string>("notice", ({ payload }) => status(payload));
  void listen<Step>("step", ({ payload: { action, approvalId, usage } }) => {
    if (mode !== "running") return;
    review(approvalId);
    if (approvalId !== null) {
      el("approve").title = "Permitir uma vez · " + describe(action);
    }
    if (
      action.kind === "done" ||
      action.kind === "ask" ||
      action.kind === "overlay"
    )
      answer = action.text;
    status(describe(action) + (usage ? " · " + usage + " tokens" : ""));
  });
}
