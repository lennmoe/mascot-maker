const tauri = window.__TAURI__;

export const invoke = tauri.core.invoke;
export const listen = tauri.event.listen;
export const fileUrl = (path) => (path ? tauri.core.convertFileSrc(path) : "");
export const pickFolder = (title) => tauri.dialog.open({ title, directory: true, multiple: false });
export const pickSave = (title, defaultPath, filters) => tauri.dialog.save({ title, defaultPath, filters });

export const EVENTS = [
  ["start", "When you start a VN"],
  ["stop", "When you stop reading"],
  ["idle", "When you go idle"],
  ["back", "When you come back"],
  ["section", "New chapter or route"],
  ["screenshot", "After a screenshot"],
  ["poke", "When you click it"],
  ["chatter", "Now and then"],
];

export const LINE_KEY = {
  start: "start",
  stop: "stop",
  idle: "idle",
  back: "back",
  section: "section",
  screenshot: "screenshot",
  poke: "pokes",
  chatter: "chatter",
};

export const eventLabel = (key) => (EVENTS.find(([event]) => event === key) || [key, key])[1];

const ICONS = {
  folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  image: "M4 5h16v14H4zM4 15l4-4 5 5M14 14l2-2 4 4M15.5 9.5h.01",
  audio: "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
  script: "M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9zM14 3v6h6M8 13h8M8 17h5",
  other: "M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9zM14 3v6h6",
  archive: "M3 4h18v4H3zM5 8v12h14V8M10 12h4",
  play: "M7 4l13 8-13 8z",
  stop: "M6 6h12v12H6z",
  plus: "M12 5v14M5 12h14",
  x: "M6 6l12 12M18 6L6 18",
  eye: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
  eyeOff: "M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.7 9.7 0 0 0 5.4-1.6M9.9 9.9a3 3 0 0 0 4.2 4.2",
  up: "M12 19V5M5 12l7-7 7 7",
  down: "M12 5v14M5 12l7 7 7-7",
  trash: "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3",
  pipette: "M12 9l3 3M4 20l1-4 9-9 3 3-9 9zM15 5l4 4 1.5-1.5a2.1 2.1 0 0 0-3-3z",
  lock: "M6 11h12v10H6zM8 11V7a4 4 0 0 1 8 0v4",
  refresh: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
  clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2",
  download: "M12 4v12M6 10l6 6 6-6M4 20h16",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4",
  sparkle: "M12 3l2 6 6 2-6 2-2 6-2-6-6-2 6-2z",
  layers: "M12 3l9 5-9 5-9-5zM3 13l9 5 9-5",
  user: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0",
  pack: "M21 8l-9-5-9 5v8l9 5 9-5zM3 8l9 5 9-5M12 13v8",
  check: "M5 12l5 5 9-10",
  file: "M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9zM14 3v6h6",
  quote: "M7 7h4v4c0 3-2 5-4 6M15 7h4v4c0 3-2 5-4 6",
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  list: "M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01",
  grid: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  send: "M22 2L11 13M22 2l-7 20-4-9-9-4z",
  info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01",
};

export function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "i");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[name] || ICONS.other);
  svg.append(path);
  return svg;
}

export function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (value === undefined || value === null || value === false) {
      continue;
    }
    if (key === "class") {
      node.className = value;
    } else if (key === "text") {
      node.textContent = value;
    } else if (key === "style" && typeof value === "object") {
      Object.assign(node.style, value);
    } else if (key.startsWith("on")) {
      node.addEventListener(key.slice(2).toLowerCase(), value);
    } else if (key in node && key !== "list") {
      node[key] = value;
    } else {
      node.setAttribute(key, value === true ? "" : value);
    }
  }
  for (const child of children.flat(Infinity)) {
    if (child === null || child === undefined || child === false) {
      continue;
    }
    node.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
  return node;
}

export function fill(node, ...children) {
  node.replaceChildren(...children.flat(Infinity).filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

export function size(bytes) {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  }
  return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export const baseName = (path) => String(path).split(/[\\/]/).pop();
export const stemOf = (path) => baseName(path).replace(/\.[^.]+$/, "");

let toastTimer = 0;
export function toast(message, { bad = false, action = null } = {}) {
  document.querySelector(".toast")?.remove();
  const node = el("div", { class: `toast${bad ? " bad" : ""}` }, message);
  if (action) {
    node.append(el("button", { class: "small", onclick: () => (action.run(), node.remove()) }, action.label));
  }
  document.body.append(node);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => node.remove(), bad ? 6000 : 3500);
}

export function failed(error) {
  toast(String(error?.message || error), { bad: true });
}

export function modal(build) {
  const back = el("div", { class: "modal-back" });
  const box = el("div", { class: "modal" });
  back.append(box);
  const close = () => back.remove();
  back.addEventListener("mousedown", (event) => event.target === back && close());
  document.addEventListener("keydown", function escape(event) {
    if (event.key === "Escape") {
      close();
      document.removeEventListener("keydown", escape);
    }
  });
  build(box, close);
  document.body.append(back);
  return close;
}

export function confirmBox(title, text, yes) {
  return new Promise((resolve) => {
    modal((box, close) => {
      box.append(
        el("h2", {}, title),
        el("p", { class: "muted" }, text),
        el(
          "div",
          { class: "row", style: { justifyContent: "flex-end" } },
          el("button", { onclick: () => (close(), resolve(false)) }, "Cancel"),
          el("button", { class: "primary", onclick: () => (close(), resolve(true)) }, yes),
        ),
      );
    });
  });
}

export function askText(title, value = "") {
  return new Promise((resolve) => {
    modal((box, close) => {
      const input = el("input", { type: "text", value });
      const done = (result) => {
        close();
        resolve(result);
      };
      input.onkeydown = (event) => event.key === "Enter" && done(input.value);
      box.append(
        el("h2", {}, title),
        input,
        el(
          "div",
          { class: "row", style: { justifyContent: "flex-end" } },
          el("button", { onclick: () => done(null) }, "Cancel"),
          el("button", { class: "primary", onclick: () => done(input.value) }, "Save"),
        ),
      );
      setTimeout(() => input.select(), 30);
    });
  });
}

export function virtualList(container, rowHeight, render) {
  const spacer = el("div", { class: "virtual" });
  const rows = el("div", { class: "virtual-rows" });
  spacer.append(rows);
  container.append(spacer);
  let items = [];
  let frame = 0;
  const draw = () => {
    frame = 0;
    const top = container.scrollTop;
    const height = container.clientHeight || 600;
    const start = Math.max(0, Math.floor(top / rowHeight) - 6);
    const end = Math.min(items.length, Math.ceil((top + height) / rowHeight) + 6);
    rows.style.transform = `translateY(${start * rowHeight}px)`;
    rows.replaceChildren(...items.slice(start, end).map((item, index) => render(item, start + index)));
  };
  const later = () => frame || (frame = requestAnimationFrame(draw));
  container.addEventListener("scroll", later);
  new ResizeObserver(later).observe(container);
  return {
    set(list) {
      items = list;
      spacer.style.height = `${list.length * rowHeight}px`;
      draw();
    },
    redraw: draw,
    reveal(index) {
      const top = index * rowHeight;
      if (top < container.scrollTop) {
        container.scrollTop = top;
      } else if (top + rowHeight > container.scrollTop + container.clientHeight) {
        container.scrollTop = top + rowHeight - container.clientHeight;
      }
      draw();
    },
  };
}

export function virtualGrid(container, cellWidth, cellHeight, render) {
  const spacer = el("div", { class: "virtual" });
  const rows = el("div", { class: "virtual-rows" });
  spacer.append(rows);
  container.append(spacer);
  let items = [];
  let columns = 1;
  let frame = 0;
  const draw = () => {
    frame = 0;
    const width = Math.max(cellWidth, container.clientWidth - 16);
    columns = Math.max(1, Math.floor(width / cellWidth));
    const total = Math.ceil(items.length / columns);
    spacer.style.height = `${total * cellHeight + 8}px`;
    const top = container.scrollTop;
    const height = container.clientHeight || 600;
    const start = Math.max(0, Math.floor(top / cellHeight) - 2);
    const end = Math.min(total, Math.ceil((top + height) / cellHeight) + 2);
    rows.style.transform = `translateY(${start * cellHeight}px)`;
    const lines = [];
    for (let row = start; row < end; row += 1) {
      const cells = [];
      for (let column = 0; column < columns; column += 1) {
        const index = row * columns + column;
        if (index < items.length) {
          cells.push(render(items[index], index));
        }
      }
      lines.push(el("div", { class: "grid-row", style: { height: `${cellHeight}px`, gridTemplateColumns: `repeat(${columns}, 1fr)` } }, cells));
    }
    rows.replaceChildren(...lines);
  };
  const later = () => frame || (frame = requestAnimationFrame(draw));
  container.addEventListener("scroll", later);
  new ResizeObserver(later).observe(container);
  return {
    set(list) {
      items = list;
      draw();
    },
    redraw: draw,
    columns: () => columns,
    reveal(index) {
      const top = Math.floor(index / columns) * cellHeight;
      if (top < container.scrollTop) {
        container.scrollTop = top;
      } else if (top + cellHeight > container.scrollTop + container.clientHeight) {
        container.scrollTop = top + cellHeight - container.clientHeight;
      }
      draw();
    },
  };
}

const thumbs = new Map();
const pendingThumbs = new Map();
const waiting = [];
let thumbRound = 0;
let thumbBusy = false;

async function pumpThumbs() {
  if (thumbBusy) {
    return;
  }
  thumbBusy = true;
  while (waiting.length) {
    const job = waiting.pop();
    pendingThumbs.delete(job.key);
    if (job.round !== thumbRound) {
      thumbs.delete(job.key);
      job.reject(new Error("skipped"));
      continue;
    }
    try {
      job.resolve(await invoke("preview", { source: job.source, entry: job.entry, kind: "image" }));
    } catch (error) {
      job.reject(error);
    }
  }
  thumbBusy = false;
}

export function newThumbRound() {
  thumbRound += 1;
}

export function thumbnail(source, entry) {
  const key = `${source}\n${entry}`;
  const pending = pendingThumbs.get(key);
  if (pending) {
    pending.round = thumbRound;
  }
  if (!thumbs.has(key)) {
    const promise = new Promise((resolve, reject) => {
      const job = { key, source, entry, round: thumbRound, resolve, reject };
      pendingThumbs.set(key, job);
      waiting.unshift(job);
    });
    promise.catch(() => {});
    thumbs.set(key, promise);
    pumpThumbs();
  }
  return thumbs.get(key);
}

export function viewer(src, title = "") {
  let zoom = 0;
  let pan = [0, 0];
  let drag = null;
  const image = el("img", { src, alt: "", draggable: false });
  const label = el("span", { class: "muted small" });
  const stage = el("div", { class: "viewer-stage checker" }, image);
  const apply = () => {
    const fit = Math.min((stage.clientWidth - 40) / image.naturalWidth, (stage.clientHeight - 40) / image.naturalHeight, 1);
    const scale = zoom || fit;
    image.style.width = `${image.naturalWidth * scale}px`;
    image.style.transform = `translate(${pan[0]}px, ${pan[1]}px)`;
    label.textContent = `${image.naturalWidth}×${image.naturalHeight} · ${Math.round(scale * 100)}%`;
  };
  const back = el("div", { class: "viewer" });
  const close = () => {
    back.remove();
    document.removeEventListener("keydown", keys);
  };
  const keys = (event) => event.key === "Escape" && close();
  const setZoom = (value) => {
    zoom = value;
    pan = [0, 0];
    apply();
  };
  back.append(
    el(
      "div",
      { class: "viewer-bar" },
      el("b", { class: "ellipsis grow" }, title),
      label,
      el("button", { class: "small", onclick: () => setZoom(0) }, "Fit"),
      el("button", { class: "small", onclick: () => setZoom(1) }, "100%"),
      el("button", { class: "small", onclick: () => setZoom(2) }, "200%"),
      el("button", { class: "ghost icon", title: "Close (Esc)", onclick: close }, icon("x")),
    ),
    stage,
  );
  stage.addEventListener("wheel", (event) => {
    event.preventDefault();
    const fit = Math.min((stage.clientWidth - 40) / image.naturalWidth, (stage.clientHeight - 40) / image.naturalHeight, 1);
    const current = zoom || fit;
    zoom = Math.min(8, Math.max(0.05, current * (event.deltaY < 0 ? 1.2 : 1 / 1.2)));
    apply();
  });
  stage.addEventListener("mousedown", (event) => {
    drag = { from: [event.clientX, event.clientY], start: [...pan] };
  });
  window.addEventListener("mousemove", (event) => {
    if (drag) {
      pan = [drag.start[0] + event.clientX - drag.from[0], drag.start[1] + event.clientY - drag.from[1]];
      apply();
    }
  });
  window.addEventListener("mouseup", () => (drag = null));
  stage.addEventListener("dblclick", () => setZoom(zoom ? 0 : 1));
  document.addEventListener("keydown", keys);
  document.body.append(back);
  image.decode().then(apply).catch(() => {});
}

export function hint(...parts) {
  return el("div", { class: "hint" }, icon("sparkle"), el("span", {}, ...parts));
}

export function blankProject() {
  return {
    version: 1,
    name: "",
    height: 320,
    volume: 100,
    image: null,
    folder: null,
    schemes: {},
    moments: Object.fromEntries(EVENTS.map(([key]) => [key, { pairs: [], sprites: [] }])),
    muted: [],
    box: [],
    reading: [],
    links: {},
    groupNames: {},
    layers: [],
    outputs: [],
    addText: true,
  };
}

const topics = new Map();
let saveTimer = 0;

export const store = {
  project: blankProject(),
  game: { folder: null, sources: [], locked: [], choices: [] },
  on(topic, handler) {
    if (!topics.has(topic)) {
      topics.set(topic, new Set());
    }
    topics.get(topic).add(handler);
  },
  emit(topic, data) {
    for (const handler of topics.get(topic) || []) {
      handler(data);
    }
  },
  save() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => invoke("save_project", { project: store.project }).catch(failed), 400);
    store.emit("project");
  },
};

export function fixProject(project) {
  const blank = blankProject();
  const fixed = { ...blank, ...(project || {}) };
  fixed.moments = { ...blank.moments, ...(fixed.moments || {}) };
  fixed.box = Array.isArray(fixed.box) ? fixed.box : [];
  for (const [key] of EVENTS) {
    fixed.moments[key] = { pairs: [], sprites: [], ...fixed.moments[key] };
  }
  return fixed;
}

const player = new Audio();
let playing = null;

export function play(path, owner = null) {
  if (playing && playing.owner === owner && !player.paused) {
    player.pause();
    playing = null;
    store.emit("playing", null);
    return;
  }
  player.src = fileUrl(path);
  player.play().catch(failed);
  playing = { path, owner };
  store.emit("playing", owner);
}

player.addEventListener("ended", () => {
  playing = null;
  store.emit("playing", null);
});

export const nowPlaying = () => (playing && !player.paused ? playing.owner : null);

export function allEntries(kind) {
  const found = [];
  for (const source of store.game.sources) {
    for (const entry of source.entries) {
      if (!kind || entry[2] === kind) {
        found.push({ source, entry });
      }
    }
  }
  return found;
}

export function momentSelect(value, onchange) {
  const select = el(
    "select",
    { onchange: () => onchange(select.value) },
    EVENTS.map(([key, label]) => el("option", { value: key, selected: key === value }, label)),
  );
  return select;
}

export function inBox(stem) {
  return store.project.box.some((item) => item.stem.toLowerCase() === stem.toLowerCase());
}

export async function keepVoice(source, entry) {
  const stem = stemOf(entry[0]);
  if (inBox(stem)) {
    toast("Already in the box");
    return;
  }
  const reply = await invoke("preview", { source: source.path, entry: entry[0], kind: "audio" });
  const file = await invoke("keep_file", { path: reply.file, name: stem });
  const link = store.project.links[stem.toLowerCase()];
  const text = store.project.addText && link ? link.text : "";
  store.project.box.push({ voice: file, stem, text, speaker: link?.speaker || "" });
  store.save();
  toast(`In the box (${store.project.box.length}). Sort them in Finish & send.`);
}

export async function keepSprite(path, moment, name) {
  const file = await invoke("keep_file", { path, name });
  store.project.moments[moment].sprites.push(file);
  store.save();
  toast(`Sprite added to “${eventLabel(moment)}”`);
}

export async function keepMain(path, name) {
  const file = await invoke("keep_file", { path, name });
  store.project.image = file;
  if (!store.project.outputs.includes(file)) {
    store.project.outputs.push(file);
  }
  store.save();
  toast("Main picture set");
}
