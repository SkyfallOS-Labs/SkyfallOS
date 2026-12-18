import "./style.css";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createIcons, Mic, Settings2, Check } from "lucide";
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
type Step = { action: Action; approve: boolean; usage?: number };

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
    // Captions of highlights sit below the frame, or above near the bottom.
    node.classList.toggle("flip", d.y + d.h > innerHeight - 140);
  });
  void listen<string>("erase", ({ payload: id }) => {
    for (const [key, node] of drawings) {
      if (id && key !== id) continue;
      node.remove();
      drawings.delete(key);
    }
  });
  let fade = 0;
  void listen<string>("heard", ({ payload }) => {
    heard.textContent = "“" + payload + "”";
    heard.hidden = false;
    window.clearTimeout(fade);
    fade = window.setTimeout(() => (heard.hidden = true), 4000);
  });
  let timeout = 0;
  let typing = 0;
  void listen<string>("card", ({ payload }) => {
    pointer.hidden = true;
    window.clearTimeout(timeout);
    window.clearInterval(typing);
    const chars = Array.from(payload);
    // Long answers type faster so they never take more than ~4 s to appear.
    const delay = Math.max(8, Math.min(28, 4000 / chars.length));
    let shown = 0;
    card.textContent = "";
    card.classList.toggle("long", chars.length > 150);
    card.classList.add("typing");
    card.hidden = false;
    typing = window.setInterval(() => {
      card.textContent += chars[shown++] ?? "";
      if (shown < chars.length) return;
      window.clearInterval(typing);
      card.classList.remove("typing");
      timeout = window.setTimeout(
        () => (card.hidden = true),
        Math.max(15000, chars.length * 120),
      );
    }, delay);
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
  });
} else {
  createIcons({
    icons: { Mic, Settings2, Check },
  });
  panel();
  void control("ready");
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
  const context: string[] = [];
  let mode: "idle" | "listening" | "transcribing" | "running" = "idle";
  function status(message: unknown) {
    el("status").textContent = String(message);
    el("status").title = String(message);
    const item = document.createElement("li");
    item.textContent = String(message);
    el("history").prepend(item);
  }
  const signal = el("signal");
  const bars = Array.from({ length: 13 }, () => {
    const bar = document.createElement("i");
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
    el("mic").title =
      next === "idle" ? "Conversar · ⌘ ⇧ Espaço" : "Parar · ⌘ ⇧ K";
    if (next === "idle") el("approve").hidden = true;
    bars.forEach((bar) => (bar.style.height = ""));
  }
  function drawer(open = false) {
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
  }
  const ready = restore().catch(status);
  el("forget").onclick = async () => {
    try {
      await invoke("forget_profile");
      (el("prefs") as HTMLFormElement).reset();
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
    el("permission").textContent = allowed
      ? "Gravação de Tela liberada"
      : request
        ? "Acesso pendente. Reabra o Skyfall após autorizar."
        : "Gravação de Tela · solicitar acesso";
    field("permission").disabled = allowed;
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
    context.push(
      JSON.stringify({
        pedido,
        resposta: (resposta ?? "").slice(0, 1500),
        ...(erro ? { erro } : {}),
      }),
    );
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
          context: context.slice(-10),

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
        await reply(String(e)).catch(status);
      }
    } finally {
      // Said too late for the task to read: run it next.
      pending.unshift(...steered);
      steered = [];
      if (id === version) {
        el("approve").hidden = true;
        change(transcribing ? "transcribing" : "listening");
      }
    }
  }
  el("approve").onclick = () => {
    el("approve").hidden = true;
    status("Executando…");
    void control("approve").catch(status);
  };

  // The transcriber marks a phrase cut off mid-sentence with "..."; wait a
  // moment for the rest instead of acting on half an instruction.
  function schedule(id: number) {
    clearTimeout(hold);
    const last = pending[pending.length - 1] ?? "";
    if (/(\.\.\.|…)$/.test(last.trim())) {
      hold = setTimeout(() => void drain(id), 2500);
    } else {
      void drain(id);
    }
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
  void listen("voice", () => void voice());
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
    steered = [];
    pending.length = 0;
    transcribing = false;
    continuous = false;
    note = null;
    change("idle");
    status("Conversa pausada · ⌘ ⇧ Espaço para retomar");
  });
  void listen<number>("level", (e) => {
    if (!continuous) return;
    const volume = Math.min(1, Math.sqrt(e.payload) * 2.8);
    bars.forEach((bar, i) => {
      const shape = 1 - Math.abs(i - 6) / 8;
      bar.style.height =
        4 +
        volume * shape * (14 + 7 * Math.sin(i + performance.now() / 120)) +
        "px";
    });
  });
  void listen<string>("notice", ({ payload }) => status(payload));
  void listen<Step>("step", ({ payload: { action, approve, usage } }) => {
    if (mode !== "running") return;
    el("approve").hidden = !approve;
    if (
      action.kind === "done" ||
      action.kind === "ask" ||
      action.kind === "overlay"
    )
      answer = action.text;
    status(describe(action) + (usage ? " · " + usage + " tokens" : ""));
  });
}
