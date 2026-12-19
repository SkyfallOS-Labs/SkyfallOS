import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { label, shortcut } from "./preferences";

const input = (id: string) => document.getElementById(id) as HTMLInputElement;
const defaults = { show: "Command+Shift+Space", halt: "Command+Shift+K" };
const keys = {
  show: localStorage.getItem("show") || defaults.show,
  halt: localStorage.getItem("halt") || defaults.halt,
};
export const stopHint = () => label(keys.halt);

export async function island(status: (message: unknown) => void) {
  const main = document.querySelector("main")!;
  const bar = input("bar");
  const drawer = input("drawer");
  const message = input("keyHelp");
  function animate() {
    main.classList.remove("arriving");
    void main.offsetWidth;
    if (drawer.hidden) main.classList.add("arriving");
  }
  await listen("reveal", async () => {
    await invoke("control", { action: drawer.hidden ? "collapse" : "expand" });
    animate();
    await invoke("control", { action: "show" });
  });
  let dragging = false;
  let settle = 0;
  bar.onmousedown = (e) => {
    if (
      e.button !== 0 ||
      !drawer.hidden ||
      (e.target as Element).closest("button")
    )
      return;
    e.preventDefault();
    dragging = true;
    main.classList.remove("arriving");
    void getCurrentWindow().startDragging().catch(status);
  };
  window.addEventListener("mouseup", () => {
    dragging = false;
  });
  window.addEventListener(
    "mousedown",
    (event) => {
      if ((event.target as Element).closest("button")) dragging = false;
    },
    true,
  );
  await listen<[number, number]>("island-moved", ({ payload }) => {
    if (!dragging || !drawer.hidden) return;
    main.classList.add("moving");
    clearTimeout(settle);
    settle = window.setTimeout(() => {
      main.classList.remove("moving");
      if (!drawer.hidden) return;
      localStorage.setItem("anchor", JSON.stringify(payload));
      void invoke("anchor", { point: payload }).catch(status);
    }, 160);
  });
  input("resetPosition").onclick = () => {
    clearTimeout(settle);
    dragging = false;
    localStorage.removeItem("anchor");
    void invoke("anchor", { point: null })
      .then(() => invoke("control", { action: "expand" }))
      .catch(status);
  };
  const anchor = localStorage.getItem("anchor");
  if (anchor) {
    try {
      await invoke("anchor", { point: JSON.parse(anchor) });
    } catch {
      localStorage.removeItem("anchor");
    }
  }
  animate();
  await invoke("control", { action: "ready" });
  const render = () => {
    for (const id of ["show", "halt"] as const)
      input(id).textContent = label(keys[id]);
    input("hide").title = "Ocultar e parar · " + label(keys.show);
  };
  async function bind(next: typeof keys) {
    try {
      await invoke("shortcuts", next);
      Object.assign(keys, next);
      localStorage.setItem("show", keys.show);
      localStorage.setItem("halt", keys.halt);
      message.textContent =
        "Clique para alterar. As mudanças são salvas na hora.";
    } catch (error) {
      message.textContent = String(error);
      status(error);
    }
    render();
  }
  for (const id of ["show", "halt"] as const) {
    const button = input(id);
    button.onclick = () => {
      button.textContent = "Pressione as teclas…";
      button.focus();
    };
    button.onblur = render;
    button.onkeydown = (event) => {
      if (event.code === "Tab") return;
      event.preventDefault();
      if (event.code === "Escape") {
        button.blur();
        return;
      }
      const value = shortcut(event);
      if (value && !event.repeat) void bind({ ...keys, [id]: value });
    };
  }
  input("resetKeys").onclick = () => void bind(defaults);
  render();
  await bind(keys);
  const login = input("login");
  login.disabled = true;
  try {
    login.checked = await invoke<boolean>("login_item", {
      initial: !localStorage.getItem("loginSet"),
    });
    localStorage.setItem("loginSet", "yes");
    login.disabled = false;
  } catch (e) {
    status(e);
  }
  login.onchange = async () => {
    login.disabled = true;
    try {
      login.checked = await invoke<boolean>("login_item", {
        enabled: login.checked,
        initial: false,
      });
    } catch (e) {
      login.checked = !login.checked;
      status(e);
    } finally {
      login.disabled = false;
    }
  };
}
