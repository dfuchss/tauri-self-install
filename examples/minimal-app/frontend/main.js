// Talks to the self-install plugin through window.__TAURI__ (withGlobalTauri).
const { invoke } = window.__TAURI__.core;

const element = (id) => document.getElementById(id);

function show(state) {
  const entry = state.menu_entry?.type;
  const link = state.links[0]?.status;
  element("state").textContent = JSON.stringify(state, null, 2);
  element("install").hidden = !entry || (entry === "installed" && link !== "not_registered");
  element("uninstall").hidden = !entry || entry === "not_installed";
  element("default").hidden = link !== "registered" && link !== "unknown";
}

async function run(command, argument) {
  element("error").textContent = "";
  try {
    show(await invoke(`plugin:self-install|${command}`, argument));
  } catch (error) {
    element("error").textContent = error;
  }
}

const target = { type: "scheme", name: "minimal-app" };
element("install").addEventListener("click", () => run("install"));
element("uninstall").addEventListener("click", () => run("uninstall"));
element("default").addEventListener("click", () => run("make_default", { target }));
// The user may have changed the default elsewhere.
window.addEventListener("focus", () => run("get_state"));
run("get_state");
