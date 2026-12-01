import { blankProject, confirmBox, el, failed, fixProject, invoke, listen, size, store, toast } from "./lib.js";
import { gamePage, scanFolder } from "./game.js";
import { composerPage } from "./composer.js";
import { voicesPage } from "./voices.js";
import { packPage } from "./pack.js";
import { THEMES, applyPalette, resolveTheme } from "./themes.js";

const TABS = [
  ["game", "Find files", "archive", gamePage],
  ["sprites", "Make the sprite", "layers", composerPage],
  ["voices", "Pick voices", "audio", voicesPage],
  ["pack", "Finish & send", "pack", packPage],
];

const tabs = document.getElementById("tabs");
const main = document.getElementById("main");
const pill = document.getElementById("garbro");
const themePick = document.getElementById("theme");
const cacheLine = document.getElementById("cache");
const pages = new Map();
let current = "game";

function counts() {
  const project = store.project;
  return {
    sprites: project.layers.length || null,
    voices: project.box.length || null,
  };
}

function drawTabs() {
  const numbers = counts();
  tabs.replaceChildren(
    ...TABS.map(([key, label], index) =>
      el(
        "button",
        { class: key === current ? "on" : "", onclick: () => show(key) },
        el("span", { class: "step" }, index + 1),
        label,
        numbers[key] ? el("span", { class: "count" }, numbers[key]) : null,
      ),
    ),
  );
}

async function refreshCache() {
  const info = await invoke("cache_info").catch(() => null);
  if (!info) {
    return;
  }
  cacheLine.replaceChildren(
    el("span", { title: "Previews and unpacked files. Your sprites and voices are kept apart." }, `Cache ${size(info.bytes)}`),
    info.bytes ? el("button", { class: "ghost small", onclick: clearCache }, "Clear") : null,
  );
}

async function clearCache() {
  const yes = await confirmBox(
    "Clear the cache?",
    "Previews and unpacked files are deleted. Your sprites and voices are kept. The game is scanned again.",
    "Clear",
  );
  if (!yes) {
    return;
  }
  try {
    await invoke("clear_cache");
    toast("Cache cleared");
    if (store.project.folder) {
      await scanFolder(store.project.folder);
    }
  } catch (error) {
    failed(error);
  }
  refreshCache();
}

export function show(key) {
  current = key;
  refreshCache();
  for (const [name, page] of pages) {
    page.node.classList.toggle("on", name === key);
  }
  pages.get(key)?.shown?.();
  drawTabs();
}

store.on("show", show);
store.on("project", drawTabs);

function drawPill(status) {
  pill.replaceChildren(
    el("i", { class: `dot${status.installed ? " on" : ""}` }),
    el("span", {}, status.installed ? `GARbro-Mod ${(status.version || "").replace(/^GARbro-Mod-?/i, "")}` : "GARbro not installed"),
  );
}

function setupTheme() {
  const saved = localStorage.getItem("theme") || "system";
  themePick.replaceChildren(
    el("option", { value: "system" }, "Match Windows"),
    ...Object.entries(THEMES).map(([key, theme]) => el("option", { value: key }, theme.label)),
  );
  themePick.value = saved === "system" || THEMES[saved] ? saved : "system";
  const apply = () => applyPalette(resolveTheme(themePick.value));
  apply();
  themePick.onchange = () => {
    localStorage.setItem("theme", themePick.value);
    apply();
  };
  matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => {
    if (themePick.value === "system") {
      apply();
    }
  });
}

function setupScreen(onReady) {
  const bar = el("i");
  const note = el("p", { class: "muted small" }, "About 25 MB, downloaded from github.com/crskycode/GARbro.");
  const button = el("button", { class: "primary" }, "Download GARbro-Mod");
  button.onclick = async () => {
    button.disabled = true;
    note.textContent = "Downloading…";
    const stop = await listen("garbro-progress", ({ payload }) => {
      if (payload.unpacking) {
        note.textContent = "Unpacking and setting up the bridge…";
        bar.style.width = "100%";
        return;
      }
      const percent = payload.total ? (payload.done / payload.total) * 100 : 0;
      bar.style.width = `${percent}%`;
      note.textContent = `Downloading… ${Math.round(payload.done / 1024 / 1024)} MB`;
    });
    try {
      const status = await invoke("garbro_install");
      drawPill(status);
      onReady();
    } catch (error) {
      failed(error);
      note.textContent = String(error);
      button.disabled = false;
    } finally {
      stop();
    }
  };
  main.replaceChildren(
    el(
      "div",
      { class: "setup" },
      el("h2", {}, "First, get GARbro"),
      el(
        "p",
        { class: "muted" },
        "Mascot Maker uses GARbro-Mod to open visual novel archives (XP3, ARC, PAK and hundreds more). It stays inside Mascot Maker's own folder.",
      ),
      el("div", { class: "progress" }, bar),
      button,
      note,
    ),
  );
}

function build() {
  main.replaceChildren();
  pages.clear();
  for (const [key, , , make] of TABS) {
    const page = make();
    page.node.classList.add("page");
    pages.set(key, page);
    main.append(page.node);
  }
  show(current);
}

async function start() {
  store.project = fixProject(await invoke("load_project"));
  const status = await invoke("garbro_status");
  drawPill(status);
  drawTabs();
  const ready = () => {
    build();
    if (store.project.folder) {
      scanFolder(store.project.folder).catch(failed);
    }
  };
  if (status.installed) {
    ready();
  } else {
    setupScreen(ready);
  }
}

document.getElementById("new-mascot").onclick = async () => {
  const yes = await confirmBox("Start a new mascot?", "This clears the current mascot, its sprites and voices.", "Start over");
  if (!yes) {
    return;
  }
  await invoke("reset_project").catch(failed);
  const folder = store.project.folder;
  const schemes = store.project.schemes;
  store.project = { ...blankProject(), folder, schemes };
  store.save();
  store.emit("reset");
  toast("New mascot started");
};

document.addEventListener("contextmenu", (event) => {
  if (!event.target.closest("input, textarea, pre")) {
    event.preventDefault();
  }
});

async function offerUpdate() {
  const update = await invoke("check_update").catch(() => null);
  if (!update) {
    return;
  }
  const note = el("span", {}, `Mascot Maker ${update.version} is out (you have ${update.current}).`);
  const later = el("button", { class: "small ghost", onclick: () => bar.remove() }, "Later");
  const install = el("button", { class: "small primary" }, "Update and restart");
  const bar = el("div", { class: "update-bar" }, note, later, install);
  install.onclick = async () => {
    install.disabled = later.disabled = true;
    note.textContent = "Downloading the update…";
    const stop = await listen("update-progress", ({ payload }) => {
      const percent = payload.total ? Math.round((payload.done / payload.total) * 100) : null;
      note.textContent = percent === null ? "Downloading the update…" : `Downloading the update… ${percent}%`;
    });
    try {
      await invoke("install_update");
    } catch (error) {
      failed(error);
      note.textContent = String(error);
      install.disabled = later.disabled = false;
    } finally {
      stop();
    }
  };
  document.body.append(bar);
}

setupTheme();
refreshCache();
start().catch(failed);
offerUpdate();
