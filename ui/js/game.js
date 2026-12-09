import {
  el,
  fill,
  failed,
  fileUrl,
  hint,
  icon,
  invoke,
  keepMain,
  keepSprite,
  keepVoice,
  modal,
  momentSelect,
  newThumbRound,
  pickFolder,
  pickSave,
  size,
  stemOf,
  store,
  thumbnail,
  toast,
  viewer,
  virtualGrid,
  virtualList,
} from "./lib.js";
import { addLayer } from "./composer.js";

const FILTERS = [
  ["image", "Pictures", "image"],
  ["audio", "Sounds", "audio"],
  ["script", "Scripts", "script"],
  ["", "All", "file"],
];

const SORTS = [
  ["name", "Name"],
  ["big", "Biggest first"],
  ["small", "Smallest first"],
];

const BACKGROUNDS = ["checker", "dark", "light"];

function remembered(key, fallback) {
  try {
    return localStorage.getItem(`mm.${key}`) || fallback;
  } catch {
    return fallback;
  }
}

function remember(key, value) {
  try {
    localStorage.setItem(`mm.${key}`, value);
  } catch {}
}

const MAX_RECENT = 8;

function recentFolders() {
  try {
    const list = JSON.parse(remembered("recent", "[]"));
    return Array.isArray(list) ? list.filter((item) => typeof item === "string") : [];
  } catch {
    return [];
  }
}

function keepRecent(list) {
  remember("recent", JSON.stringify(list.slice(0, MAX_RECENT)));
}

function rememberFolder(folder) {
  const same = (item) => item.toLowerCase() === folder.toLowerCase();
  keepRecent([folder, ...recentFolders().filter((item) => !same(item))]);
}

function forgetFolder(folder) {
  keepRecent(recentFolders().filter((item) => item !== folder));
}

function folderName(folder) {
  return folder.split(/[\\/]/).filter(Boolean).pop() || folder;
}

function recentRow(folder, pick, redraw) {
  return el(
    "div",
    { class: "recent-item", title: folder, onclick: () => pick(folder) },
    icon("folder"),
    el("div", { class: "grow ellipsis" }, el("b", {}, folderName(folder)), el("div", { class: "muted small ellipsis" }, folder)),
    el(
      "button",
      {
        class: "ghost icon small",
        title: "Remove from the list",
        onclick: (event) => {
          event.stopPropagation();
          forgetFolder(folder);
          redraw();
        },
      },
      icon("x"),
    ),
  );
}

function recentMenu(anchor) {
  document.querySelector(".recent-menu")?.remove();
  const menu = el("div", { class: "recent-menu" });
  const close = () => {
    menu.remove();
    document.removeEventListener("mousedown", outside);
    document.removeEventListener("keydown", escape);
  };
  const outside = (event) => !menu.contains(event.target) && !anchor.contains(event.target) && close();
  const escape = (event) => event.key === "Escape" && close();
  const pick = (folder) => {
    close();
    scanFolder(folder).catch(failed);
  };
  const fillMenu = () => {
    const list = recentFolders();
    fill(menu, list.length ? list.map((folder) => recentRow(folder, pick, fillMenu)) : el("div", { class: "muted small", style: { padding: "8px 10px" } }, "No recent folders yet."));
  };
  fillMenu();
  const box = anchor.getBoundingClientRect();
  menu.style.left = `${box.left}px`;
  menu.style.top = `${box.bottom + 6}px`;
  document.body.append(menu);
  setTimeout(() => {
    document.addEventListener("mousedown", outside);
    document.addEventListener("keydown", escape);
  });
}

const ui = {
  source: -1,
  filter: "image",
  query: "",
  sort: remembered("sort", "name"),
  view: remembered("view", "grid"),
  background: remembered("background", "checker"),
  selected: null,
  visible: [],
  moment: "poke",
  busy: false,
};

let refs = null;

const keyOf = (item) => `${item.source.path}\n${item.entry[0]}`;

function countOf(source, kind) {
  return source.entries.reduce((sum, entry) => sum + (entry[2] === kind ? 1 : 0), 0);
}

function sortSources(sources) {
  return sources.sort((a, b) => (a.kind === "folder") - (b.kind === "folder") || a.name.localeCompare(b.name));
}

export async function scanFolder(folder) {
  ui.busy = true;
  ui.source = -1;
  ui.selected = null;
  store.game = { folder, sources: [], locked: [], choices: [] };
  draw();
  try {
    const found = await invoke("scan_game", { folder });
    rememberFolder(folder);
    store.game = { folder, sources: found.sources, locked: found.locked, choices: found.choices };
    store.project.folder = folder;
    store.save();
    const saved = store.project.schemes || {};
    const byScheme = new Map();
    for (const item of found.locked) {
      const scheme = saved[item.path];
      if (scheme) {
        byScheme.set(scheme, [...(byScheme.get(scheme) || []), item.path]);
      }
    }
    for (const [scheme, paths] of byScheme) {
      await unlock(paths, scheme, true, true);
    }
    for (const item of store.game.locked) {
      delete store.project.schemes[item.path];
    }
    store.save();
  } finally {
    ui.busy = false;
    sortSources(store.game.sources);
    draw();
    store.emit("sources");
  }
}

async function unlock(paths, scheme, check, quiet = false) {
  const reply = await invoke("unlock_archives", { folder: store.game.folder, paths, scheme, check });
  const opened = new Set(reply.sources.map((source) => source.path));
  store.game.sources = sortSources([...store.game.sources, ...reply.sources]);
  store.game.locked = store.game.locked.filter((item) => !opened.has(item.path));
  for (const path of opened) {
    store.project.schemes[path] = scheme;
  }
  store.save();
  if (!quiet) {
    if (reply.sources.length) {
      toast(`${reply.sources.length} archive${reply.sources.length === 1 ? "" : "s"} unlocked`);
    } else {
      toast(
        kirikiriLocked()
          ? "That key doesn't fit. Try another title, or “Collect while playing” to save files as the game opens them."
          : "That key doesn't fit. Try another title. If none fit, the game was probably updated after GARbro learned its key.",
        { bad: true },
      );
    }
  }
  draw();
  store.emit("sources");
}

function kirikiriLocked() {
  return store.game.locked.some((item) => /\.xp3$/i.test(item.name));
}

function collectWhilePlaying() {
  const folder = store.game.folder;
  modal((box, close) => {
    const status = el("p", { class: "small" });
    const start = el("button", { class: "primary" }, icon("play"), " Start the game");
    const done = el("button", { onclick: () => finish() }, "Done");
    let polling = false;
    const finish = async () => {
      polling = false;
      close();
      await scanFolder(folder);
    };
    const show = (reply) => {
      status.textContent = reply.running
        ? `The game is running. ${reply.files} file${reply.files === 1 ? "" : "s"} saved so far.`
        : `${reply.files} file${reply.files === 1 ? "" : "s"} saved.`;
    };
    const poll = async () => {
      while (polling && box.isConnected) {
        await new Promise((resolve) => setTimeout(resolve, 2000));
        if (!polling || !box.isConnected) {
          return;
        }
        try {
          const reply = await invoke("dump_status", { folder });
          show(reply);
          if (!reply.running) {
            await finish();
          }
        } catch (error) {
          polling = false;
          failed(error);
        }
      }
    };
    start.onclick = async () => {
      start.disabled = true;
      start.textContent = "Starting…";
      try {
        show(await invoke("dump_start", { folder }));
        start.style.display = "none";
        polling = true;
        poll();
      } catch (error) {
        failed(error);
        start.disabled = false;
        start.replaceChildren(icon("play"), " Start the game");
      }
    };
    box.append(
      el("h2", {}, "Collect while playing"),
      el(
        "p",
        { class: "muted small" },
        "GARbro doesn't have the key for this game, so Mascot Maker starts the game with KrkrDump and saves every file the game opens. Play the scenes you want: sprites are saved when characters appear, voices when they're spoken, and scripts when a scene starts.",
      ),
      el("p", { class: "muted small" }, "For a Steam game, open Steam first. Close the game when you're done and the files show up as “Collected while playing”."),
      status,
      el("div", { class: "row", style: { justifyContent: "flex-end" } }, done, start),
    );
    invoke("dump_status", { folder }).then((reply) => reply.files && show(reply), () => {});
  });
}

function schemePicker() {
  const locked = store.game.locked;
  const choices = store.game.choices.map(String);
  let picked = "";
  modal((box, close) => {
    const search = el("input", { type: "search", placeholder: "Search the game's title…" });
    const list = el("div", { class: "choice-list" });
    const go = el("button", { class: "primary", disabled: true }, "Unlock");
    const anyway = el("button", { disabled: true, title: "Skip the check that a file can be read" }, "Open anyway");
    const rows = virtualList(list, 30, (choice) =>
      el(
        "div",
        {
          class: `list-item${choice === picked ? " on" : ""}`,
          onclick: () => {
            picked = choice;
            go.disabled = anyway.disabled = false;
            rows.redraw();
          },
          ondblclick: () => go.click(),
        },
        el("span", { class: "ellipsis" }, choice),
      ),
    );
    const filter = () => {
      const query = search.value.trim().toLowerCase();
      rows.set(query ? choices.filter((choice) => choice.toLowerCase().includes(query)) : choices);
    };
    search.oninput = filter;
    const run = async (check) => {
      go.disabled = anyway.disabled = true;
      go.textContent = "Trying…";
      try {
        await unlock(
          locked.map((item) => item.path),
          picked,
          check,
        );
        close();
      } catch (error) {
        failed(error);
      } finally {
        go.textContent = "Unlock";
        go.disabled = anyway.disabled = !picked;
      }
    };
    go.onclick = () => run(true);
    anyway.onclick = () => run(false);
    box.append(
      el("h2", {}, "Which game is it?"),
      el(
        "p",
        { class: "muted small" },
        `${locked.length} archive${locked.length === 1 ? " is" : "s are"} encrypted (`,
        locked
          .slice(0, 4)
          .map((item) => item.name)
          .join(", "),
        locked.length > 4 ? "…" : "",
        "). Pick the game's title so GARbro knows the key.",
      ),
      search,
      list,
      el("div", { class: "row", style: { justifyContent: "flex-end" } }, el("button", { onclick: close }, "Cancel"), anyway, go),
    );
    filter();
    setTimeout(() => search.focus(), 30);
  });
}

function visibleEntries() {
  const sources = ui.source === -1 ? store.game.sources : [store.game.sources[ui.source]].filter(Boolean);
  const query = ui.query.toLowerCase();
  const found = [];
  for (const source of sources) {
    for (const entry of source.entries) {
      if (ui.filter && entry[2] !== ui.filter) {
        continue;
      }
      if (query && !entry[0].toLowerCase().includes(query)) {
        continue;
      }
      found.push({ source, entry });
    }
  }
  if (ui.sort === "big") {
    found.sort((a, b) => b.entry[1] - a.entry[1]);
  } else if (ui.sort === "small") {
    found.sort((a, b) => a.entry[1] - b.entry[1]);
  }
  return found;
}

function drawSources() {
  const sources = store.game.sources;
  const total = (kind) => sources.reduce((sum, source) => sum + countOf(source, kind), 0);
  const item = (index, name, sub, numbers) =>
    el(
      "div",
      {
        class: `source${ui.source === index ? " on" : ""}`,
        onclick: () => {
          ui.source = index;
          drawSources();
          drawEntries();
        },
      },
      el("div", { class: "ellipsis", title: name }, name),
      el(
        "div",
        { class: "counts" },
        sub ? el("span", {}, sub) : null,
        el("span", { title: "Pictures" }, icon("image"), numbers[0]),
        el("span", { title: "Sounds" }, icon("audio"), numbers[1]),
        el("span", { title: "Scripts" }, icon("script"), numbers[2]),
      ),
    );
  fill(
    refs.sources,
    sources.length ? item(-1, "Everything", "", [total("image"), total("audio"), total("script")]) : null,
    sources.map((source, index) =>
      item(index, source.name, source.format || (source.kind === "folder" ? "files" : ""), [
        countOf(source, "image"),
        countOf(source, "audio"),
        countOf(source, "script"),
      ]),
    ),
    store.game.locked.length
      ? el(
          "div",
          { class: "source locked", onclick: schemePicker },
          el("div", { class: "row" }, icon("lock"), `${store.game.locked.length} encrypted`),
          el("div", { class: "counts" }, "Click to pick the game"),
        )
      : null,
  );
}

function drawEntries() {
  ui.visible = visibleEntries();
  const grid = ui.view === "grid";
  refs.listBox.style.display = grid ? "none" : "";
  refs.gridBox.style.display = grid ? "" : "none";
  newThumbRound();
  if (grid) {
    refs.grid.set(ui.visible);
  } else {
    refs.list.set(ui.visible);
  }
  refs.count.textContent = ui.visible.length ? `${ui.visible.length.toLocaleString()} file${ui.visible.length === 1 ? "" : "s"}` : "";
  for (const button of refs.chips.children) {
    button.classList.toggle("on", button.dataset.kind === ui.filter);
  }
  fill(refs.sort, icon(ui.sort === "small" ? "up" : "down"), ` ${SORTS.find(([key]) => key === ui.sort)[1]}`);
  refs.listView.classList.toggle("on", !grid);
  refs.gridView.classList.toggle("on", grid);
}

function isSelected(item) {
  return ui.selected && keyOf(ui.selected) === keyOf(item);
}

function entryRow(item, index) {
  const [name, bytes, kind] = item.entry;
  return el(
    "div",
    { class: `list-item${isSelected(item) ? " on" : ""}`, onclick: () => select(index) },
    el("span", { class: `kind ${kind}` }, icon(kind)),
    el("span", { class: "ellipsis", title: name }, name),
    el("span", { class: "size" }, size(bytes)),
  );
}

function entryCell(item, index) {
  const [name, bytes, kind] = item.entry;
  const picture = el("div", { class: `tile-pic ${ui.background}` }, el("span", { class: `kind ${kind}` }, icon(kind)));
  if (kind === "image") {
    thumbnail(item.source.path, name)
      .then((reply) => {
        fill(picture, el("img", { src: fileUrl(reply.file), alt: "", loading: "lazy", decoding: "async" }));
      })
      .catch(() => {});
  }
  return el(
    "div",
    { class: `tile${isSelected(item) ? " on" : ""}`, onclick: () => select(index), ondblclick: () => openViewer() },
    picture,
    el("div", { class: "tile-name ellipsis", title: name }, name.split("/").pop()),
    el("div", { class: "tile-size" }, size(bytes)),
  );
}

function select(index) {
  const item = ui.visible[index];
  if (!item) {
    return;
  }
  ui.selected = item;
  if (ui.view === "grid") {
    refs.grid.reveal(index);
  } else {
    refs.list.reveal(index);
  }
  showPreview(item, index);
}

function step(delta) {
  const index = ui.selected ? ui.visible.findIndex((item) => keyOf(item) === keyOf(ui.selected)) : -1;
  select(Math.max(0, Math.min(ui.visible.length - 1, index + delta)));
}

let previewToken = 0;
let shownImage = null;

function openViewer() {
  if (shownImage) {
    viewer(fileUrl(shownImage.file), shownImage.name);
  }
}

function fact(label, value) {
  return value === null || value === undefined || value === "" ? null : [el("dt", {}, label), el("dd", { title: String(value) }, value)];
}

function saveButton(file, name) {
  return el(
    "button",
    {
      class: "ghost small",
      onclick: async () => {
        const ext = (file.match(/\.[^.\\/]+$/) || [""])[0];
        const dest = await pickSave("Save the file", `${stemOf(name)}${ext}`, []);
        if (dest) {
          invoke("save_copy", { from: file, to: dest })
            .then(() => toast("Saved", { action: { label: "Show", run: () => invoke("reveal", { path: dest }) } }))
            .catch(failed);
        }
      },
    },
    icon("download"),
    " Save file…",
  );
}

function navigation(index) {
  return el(
    "div",
    { class: "preview-nav" },
    el("button", { class: "ghost icon", title: "Previous", disabled: index <= 0, onclick: () => step(-1) }, icon("left")),
    el("span", { class: "muted small" }, `${(index + 1).toLocaleString()} / ${ui.visible.length.toLocaleString()}`),
    el("button", { class: "ghost icon", title: "Next", disabled: index >= ui.visible.length - 1, onclick: () => step(1) }, icon("right")),
  );
}

function section(title, ...children) {
  return el("div", { class: "preview-section" }, el("div", { class: "section-title" }, title), ...children);
}

async function openNested(item, button) {
  const label = `${item.source.name} › ${item.entry[0].split("/").pop()}`;
  if (!store.game.sources.some((source) => source.name === label)) {
    button.disabled = true;
    button.textContent = "Opening…";
    try {
      const source = await invoke("open_nested", { source: item.source.path, entry: item.entry[0], label });
      store.game.sources = sortSources([...store.game.sources, source]);
      store.emit("sources");
    } catch (error) {
      failed(error);
      button.disabled = false;
      button.textContent = "Open what's inside";
      return;
    }
  }
  ui.source = store.game.sources.findIndex((source) => source.name === label);
  ui.selected = null;
  drawSources();
  drawEntries();
}

async function showPreview(item, index) {
  const token = ++previewToken;
  const [name, bytes, kind] = item.entry;
  const box = refs.preview;
  shownImage = null;
  const head = el(
    "div",
    { class: "preview-head" },
    el("div", { class: "grow", style: { minWidth: 0 } }, el("h3", { class: "ellipsis", title: name }, name.split("/").pop())),
    navigation(index),
  );
  fill(box, head, el("div", { class: "muted small" }, "Opening…"));
  const base = [fact("File size", size(bytes)), fact("Archive", item.source.name), fact("Path", name)];
  try {
    if (kind === "archive") {
      const open = el("button", { class: "primary" }, "Open what's inside");
      open.onclick = () => openNested(item, open);
      fill(
        box,
        head,
        el("p", { class: "muted" }, "This file is an archive of its own, like a picture made of layers. Open it to see its files."),
        el("div", { class: "row" }, open),
        el("dl", { class: "facts-table" }, base),
      );
      return;
    }
    if (kind === "image" || kind === "other") {
      const reply = await invoke("preview", { source: item.source.path, entry: name, kind: "image" });
      if (token !== previewToken) {
        return;
      }
      shownImage = { file: reply.file, name };
      const stem = stemOf(name);
      const frame = el("div", { class: `preview-image ${ui.background}`, title: "Click to zoom", onclick: openViewer }, el("img", { src: fileUrl(reply.file), alt: "" }));
      const backgrounds = el(
        "div",
        { class: "bg-pick" },
        BACKGROUNDS.map((background) =>
          el("button", {
            class: `swatch-button ${background}${background === ui.background ? " on" : ""}`,
            title: `${background} background`,
            onclick: () => {
              ui.background = background;
              remember("background", background);
              showPreview(item, index);
              if (ui.view === "grid") {
                refs.grid.redraw();
              }
            },
          }),
        ),
      );
      fill(
        box,
        head,
        frame,
        el("div", { class: "row" }, backgrounds, el("span", { class: "subtle small grow" }, "Click the picture to zoom"), saveButton(reply.file, name)),
        el(
          "dl",
          { class: "facts-table" },
          fact("Size", `${reply.width} × ${reply.height} px`),
          reply.x || reply.y ? fact("Offset", `${reply.x}, ${reply.y}`) : null,
          base,
        ),
        section(
          "Use this picture",
          el(
            "div",
            { class: "add-to" },
            el(
              "button",
              {
                class: "primary",
                onclick: () => {
                  addLayer({ file: reply.file, name: stem, x: reply.x || 0, y: reply.y || 0, width: reply.width, height: reply.height });
                  toast("Added to the sprite composer", { action: { label: "Open", run: () => store.emit("show", "sprites") } });
                },
              },
              icon("layers"),
              " Add to composer",
            ),
            el("button", { onclick: () => keepMain(reply.file, stem).catch(failed) }, "Set as main picture"),
          ),
          el(
            "div",
            { class: "add-to" },
            el("span", { class: "muted small" }, "Show it"),
            momentSelect(ui.moment, (value) => (ui.moment = value)),
            el("button", { onclick: () => keepSprite(reply.file, ui.moment, stem).catch(failed) }, icon("plus"), " Add sprite"),
          ),
        ),
      );
      return;
    }
    if (kind === "audio") {
      const reply = await invoke("preview", { source: item.source.path, entry: name, kind: "audio" });
      if (token !== previewToken) {
        return;
      }
      const duration = el("dd", {}, "…");
      const audio = el("audio", { controls: true, src: fileUrl(reply.file), autoplay: true });
      audio.addEventListener("loadedmetadata", () => {
        duration.textContent = Number.isFinite(audio.duration) ? `${audio.duration.toFixed(1)} s` : "?";
      });
      const link = store.project.links[stemOf(name).toLowerCase()];
      fill(
        box,
        head,
        el("div", { class: "audio-card" }, icon("audio"), audio),
        link
          ? el("div", { class: "line-card" }, link.speaker ? el("div", { class: "speaker" }, link.speaker) : null, el("div", {}, link.text))
          : el("div", { class: "subtle small" }, "No line linked yet. Use “Find lines in scripts” in Voices."),
        el("div", { class: "row" }, el("span", { class: "grow" }), saveButton(reply.file, name)),
        el("dl", { class: "facts-table" }, el("dt", {}, "Length"), duration, fact("Format", (reply.source || "?").toUpperCase()), base),
        section(
          "Use this voice",
          el(
            "div",
            { class: "add-to" },
            el("button", { class: "primary", onclick: () => keepVoice(item.source, item.entry).catch(failed) }, icon("plus"), " Add to the box"),
          ),
        ),
      );
      return;
    }
    const reply = await invoke("preview", { source: item.source.path, entry: name, kind: "script" });
    if (token !== previewToken) {
      return;
    }
    fill(
      box,
      head,
      el("div", { class: "row" }, el("span", { class: "grow" }), reply.file ? saveButton(reply.file, name) : null),
      el("dl", { class: "facts-table" }, reply.lines ? fact("Lines", reply.lines.toLocaleString()) : null, base),
      reply.text === null
        ? el("p", { class: "muted" }, "This file isn't plain text (it's probably compiled), so it can't be shown.")
        : el("pre", {}, reply.text, reply.cut ? "\n…" : ""),
    );
  } catch (error) {
    if (token === previewToken) {
      fill(box, head, el("p", { class: "muted" }, `Couldn't open it: ${error}`), el("dl", { class: "facts-table" }, base));
    }
  }
}

function draw() {
  if (!refs) {
    return;
  }
  const game = store.game;
  refs.path.textContent = game.folder || "No game opened yet";
  refs.rescan.disabled = !game.folder || ui.busy;
  refs.open.disabled = ui.busy;
  refs.recent.disabled = ui.busy;
  fill(refs.banner);
  refs.banner.style.display = "none";
  if (game.locked.length && !ui.busy) {
    refs.banner.style.display = "flex";
    refs.banner.append(
      icon("lock"),
      el("span", { class: "grow" }, `${game.locked.length} archive${game.locked.length === 1 ? " is" : "s are"} encrypted.`),
      el("button", { class: "small primary", onclick: schemePicker }, "Pick the game"),
      kirikiriLocked() ? el("button", { class: "small", onclick: collectWhilePlaying }, icon("play"), " Collect while playing") : null,
    );
  }
  if (ui.busy) {
    fill(refs.sources, el("div", { class: "empty" }, el("div", { class: "spinner" }), el("b", {}, "Looking through the game…"), "Big games can take a minute."));
    refs.list.set([]);
    refs.grid.set([]);
    return;
  }
  if (!game.sources.length) {
    const recent = game.folder ? [] : recentFolders();
    fill(
      refs.sources,
      el(
        "div",
        { class: "empty" },
        el("b", {}, game.folder ? "Nothing GARbro can open here" : "Open a game folder"),
        game.folder ? "Try the folder with the game's .exe." : "Pick the folder where the visual novel is installed.",
        recent.length
          ? el(
              "div",
              { class: "recent-list" },
              el("div", { class: "muted small" }, "Recent"),
              recent.map((folder) => recentRow(folder, (pick) => scanFolder(pick).catch(failed), draw)),
            )
          : null,
      ),
    );
  } else {
    drawSources();
  }
  drawEntries();
}

export function gamePage() {
  const path = el("span", { class: "muted small ellipsis grow" });
  const open = el("button", { class: "primary" }, icon("folder"), " Open game folder");
  const rescan = el("button", { class: "ghost" }, icon("refresh"), " Rescan");
  const recent = el("button", { class: "ghost", title: "Folders you opened before" }, icon("clock"), " Recent");
  recent.onclick = () => (document.querySelector(".recent-menu") ? document.querySelector(".recent-menu").remove() : recentMenu(recent));
  const search = el("input", { type: "search", placeholder: "Filter by name", style: { width: "140px" } });
  const chips = el(
    "div",
    { class: "chips" },
    FILTERS.map(([kind, label, glyph]) =>
      el(
        "button",
        {
          "data-kind": kind,
          onclick: () => {
            ui.filter = kind;
            drawEntries();
          },
        },
        icon(glyph),
        label,
      ),
    ),
  );
  const sort = el("button", {
    class: "small",
    title: "Sort by name or file size",
    onclick: () => {
      const order = SORTS.map(([key]) => key);
      ui.sort = order[(order.indexOf(ui.sort) + 1) % order.length];
      remember("sort", ui.sort);
      drawEntries();
    },
  });
  const setView = (view) => {
    ui.view = view;
    remember("view", view);
    drawEntries();
  };
  const listView = el("button", { class: "ghost icon", title: "List", onclick: () => setView("list") }, icon("list"));
  const gridView = el("button", { class: "ghost icon", title: "Thumbnails", onclick: () => setView("grid") }, icon("grid"));
  const count = el("span", { class: "muted small", style: { whiteSpace: "nowrap" } });
  const listBox = el("div", { class: "pane-body", tabindex: 0 });
  const gridBox = el("div", { class: "pane-body", tabindex: 0 });
  const preview = el(
    "div",
    { class: "pane-body preview" },
    el("div", { class: "empty" }, icon("image"), el("b", {}, "Nothing picked yet"), "Click a file to see it here. Use the arrow keys to go through them."),
  );
  const sources = el("div", { class: "pane-body" });
  const banner = el("div", { class: "banner" });
  const node = el(
    "section",
    {},
    el("div", { class: "toolbar" }, open, recent, path, rescan),
    hint("Open the game's folder, pick an archive on the left, then click files to preview them. Good pictures go to the composer, good voices go to a moment."),
    banner,
    el(
      "div",
      { class: "panes", style: { gridTemplateColumns: "240px minmax(0, 1fr) 400px" } },
      el("div", { class: "pane" }, el("div", { class: "pane-head" }, el("h3", {}, "Archives")), sources),
      el(
        "div",
        { class: "pane" },
        el("div", { class: "pane-head" }, chips, el("span", { class: "grow" }), count, sort, el("div", { class: "view-toggle" }, listView, gridView), search),
        listBox,
        gridBox,
      ),
      el("div", { class: "pane" }, preview),
    ),
  );
  refs = {
    path,
    open,
    recent,
    rescan,
    chips,
    sort,
    listView,
    gridView,
    count,
    preview,
    sources,
    banner,
    listBox,
    gridBox,
    list: virtualList(listBox, 30, entryRow),
    grid: virtualGrid(gridBox, 150, 176, entryCell),
  };

  open.onclick = async () => {
    const folder = await pickFolder("Pick the visual novel's folder");
    if (folder) {
      scanFolder(folder).catch(failed);
    }
  };
  rescan.onclick = () => store.game.folder && scanFolder(store.game.folder).catch(failed);
  search.oninput = () => {
    ui.query = search.value.trim();
    drawEntries();
  };
  for (const box of [listBox, gridBox]) {
    box.addEventListener("keydown", (event) => {
      const columns = ui.view === "grid" ? refs.grid.columns() : 1;
      const moves = { ArrowDown: columns, ArrowUp: -columns, ArrowRight: 1, ArrowLeft: -1 };
      if (event.key === "Enter" && shownImage) {
        openViewer();
        return;
      }
      if (!(event.key in moves) || (ui.view !== "grid" && (event.key === "ArrowLeft" || event.key === "ArrowRight"))) {
        return;
      }
      event.preventDefault();
      step(moves[event.key]);
    });
    box.addEventListener("click", () => box.focus());
  }
  store.on("reset", draw);
  draw();
  return { node };
}
