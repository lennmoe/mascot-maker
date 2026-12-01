import { fill, el, failed, hint, icon, invoke, momentSelect, store, toast } from "./lib.js";

const images = new Map();
const ui = { selected: null, picking: false, moment: "poke", drag: null, scale: 1, origin: [0, 0] };
let refs = null;

const layers = () => store.project.layers;
const selectedLayer = () => layers().find((layer) => layer.id === ui.selected) || null;

export function addLayer({ file, name, x = 0, y = 0, width = 0, height = 0 }) {
  const layer = { id: `l${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`, file, name, x, y, width, height, visible: true, key: null };
  layers().push(layer);
  ui.selected = layer.id;
  store.save();
  draw();
}

async function load(layer) {
  const known = images.get(layer.id);
  if (known && known.file === layer.file) {
    return known;
  }
  const entry = { file: layer.file, image: null, processed: null, keyed: undefined, failed: false };
  images.set(layer.id, entry);
  try {
    const url = await invoke("data_url", { path: layer.file });
    const image = new Image();
    image.src = url;
    await image.decode();
    entry.image = image;
    layer.width = image.naturalWidth;
    layer.height = image.naturalHeight;
  } catch {
    entry.failed = true;
  }
  return entry;
}

function keyed(layer, entry) {
  const signature = JSON.stringify(layer.key);
  if (entry.processed && entry.keyed === signature) {
    return entry.processed;
  }
  const canvas = document.createElement("canvas");
  canvas.width = entry.image.naturalWidth;
  canvas.height = entry.image.naturalHeight;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  context.drawImage(entry.image, 0, 0);
  if (layer.key) {
    const data = context.getImageData(0, 0, canvas.width, canvas.height);
    const pixels = data.data;
    const [r, g, b] = layer.key.color;
    const tolerance = layer.key.tol;
    const soft = 18;
    for (let i = 0; i < pixels.length; i += 4) {
      const distance = Math.max(Math.abs(pixels[i] - r), Math.abs(pixels[i + 1] - g), Math.abs(pixels[i + 2] - b));
      if (distance <= tolerance) {
        pixels[i + 3] = 0;
      } else if (distance <= tolerance + soft) {
        pixels[i + 3] = Math.round(pixels[i + 3] * ((distance - tolerance) / soft));
      }
    }
    context.putImageData(data, 0, 0);
  }
  entry.processed = canvas;
  entry.keyed = signature;
  return canvas;
}

function bounds(list) {
  const shown = list.filter((layer) => layer.visible && layer.width && layer.height);
  if (!shown.length) {
    return null;
  }
  const left = Math.min(...shown.map((layer) => layer.x));
  const top = Math.min(...shown.map((layer) => layer.y));
  const right = Math.max(...shown.map((layer) => layer.x + layer.width));
  const bottom = Math.max(...shown.map((layer) => layer.y + layer.height));
  return { left, top, width: right - left, height: bottom - top };
}

function compose(scale = 1) {
  const box = bounds(layers());
  const canvas = document.createElement("canvas");
  if (!box) {
    return { canvas, box: null };
  }
  canvas.width = Math.max(1, Math.round(box.width * scale));
  canvas.height = Math.max(1, Math.round(box.height * scale));
  const context = canvas.getContext("2d");
  context.imageSmoothingQuality = "high";
  for (const layer of layers()) {
    const entry = images.get(layer.id);
    if (!layer.visible || !entry?.image) {
      continue;
    }
    context.drawImage(keyed(layer, entry), (layer.x - box.left) * scale, (layer.y - box.top) * scale, layer.width * scale, layer.height * scale);
  }
  return { canvas, box };
}

function trimmed(canvas) {
  const context = canvas.getContext("2d", { willReadFrequently: true });
  const { data, width, height } = context.getImageData(0, 0, canvas.width, canvas.height);
  let [left, top, right, bottom] = [width, height, -1, -1];
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      if (data[(y * width + x) * 4 + 3] > 8) {
        left = Math.min(left, x);
        right = Math.max(right, x);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y);
      }
    }
  }
  if (right < 0) {
    return canvas;
  }
  const out = document.createElement("canvas");
  out.width = right - left + 1;
  out.height = bottom - top + 1;
  out.getContext("2d").drawImage(canvas, left, top, out.width, out.height, 0, 0, out.width, out.height);
  return out;
}

async function render() {
  if (!refs) {
    return;
  }
  await Promise.all(layers().map(load));
  const stage = refs.stage;
  const wrap = refs.wrap;
  const box = bounds(layers());
  refs.empty.style.display = layers().length ? "none" : "grid";
  stage.style.display = box ? "block" : "none";
  if (!box) {
    return;
  }
  const room = [Math.max(100, wrap.clientWidth - 40), Math.max(100, wrap.clientHeight - 40)];
  ui.scale = Math.min(1, room[0] / box.width, room[1] / box.height);
  ui.origin = [box.left, box.top];
  const ratio = window.devicePixelRatio || 1;
  stage.width = Math.round(box.width * ui.scale * ratio);
  stage.height = Math.round(box.height * ui.scale * ratio);
  stage.style.width = `${box.width * ui.scale}px`;
  stage.style.height = `${box.height * ui.scale}px`;
  const context = stage.getContext("2d");
  context.clearRect(0, 0, stage.width, stage.height);
  const { canvas } = compose(ui.scale * ratio);
  context.drawImage(canvas, 0, 0);
  const layer = selectedLayer();
  if (layer && layer.visible && !ui.picking) {
    const s = ui.scale * ratio;
    context.strokeStyle = "rgba(88,101,242,0.9)";
    context.lineWidth = Math.max(1, ratio);
    context.setLineDash([6 * ratio, 4 * ratio]);
    context.strokeRect((layer.x - box.left) * s + 0.5, (layer.y - box.top) * s + 0.5, layer.width * s - 1, layer.height * s - 1);
  }
  refs.size.textContent = `${box.width}×${box.height}`;
}

function toImage(event) {
  const rect = refs.stage.getBoundingClientRect();
  return [(event.clientX - rect.left) / ui.scale + ui.origin[0], (event.clientY - rect.top) / ui.scale + ui.origin[1]];
}

function solidAt(layer, x, y) {
  const entry = images.get(layer.id);
  if (!entry?.image) {
    return false;
  }
  const lx = Math.floor(x - layer.x);
  const ly = Math.floor(y - layer.y);
  if (lx < 0 || ly < 0 || lx >= layer.width || ly >= layer.height) {
    return false;
  }
  const canvas = keyed(layer, entry);
  return canvas.getContext("2d", { willReadFrequently: true }).getImageData(lx, ly, 1, 1).data[3] > 10;
}

function colorAt(layer, x, y) {
  const entry = images.get(layer.id);
  const canvas = document.createElement("canvas");
  canvas.width = layer.width;
  canvas.height = layer.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  context.drawImage(entry.image, 0, 0);
  const lx = Math.max(0, Math.min(layer.width - 1, Math.floor(x - layer.x)));
  const ly = Math.max(0, Math.min(layer.height - 1, Math.floor(y - layer.y)));
  const [r, g, b] = context.getImageData(lx, ly, 1, 1).data;
  return [r, g, b];
}

function onDown(event) {
  const [x, y] = toImage(event);
  if (ui.picking) {
    const layer = selectedLayer();
    if (layer && images.get(layer.id)?.image) {
      layer.key = { color: colorAt(layer, x, y), tol: layer.key?.tol ?? 24 };
      store.save();
    }
    ui.picking = false;
    refs.stage.classList.remove("picking");
    draw();
    return;
  }
  const hit = [...layers()].reverse().find((layer) => layer.visible && solidAt(layer, x, y));
  if (hit) {
    ui.selected = hit.id;
    ui.drag = { id: hit.id, from: [x, y], start: [hit.x, hit.y] };
    drawLayers();
    drawTools();
    render();
  }
}

function onMove(event) {
  if (!ui.drag) {
    return;
  }
  const layer = layers().find((item) => item.id === ui.drag.id);
  if (!layer) {
    return;
  }
  const [x, y] = toImage(event);
  layer.x = Math.round(ui.drag.start[0] + x - ui.drag.from[0]);
  layer.y = Math.round(ui.drag.start[1] + y - ui.drag.from[1]);
  render();
  drawTools();
}

function onUp() {
  if (ui.drag) {
    ui.drag = null;
    store.save();
  }
}

function move(index, step) {
  const list = layers();
  const target = index + step;
  if (target < 0 || target >= list.length) {
    return;
  }
  [list[index], list[target]] = [list[target], list[index]];
  store.save();
  draw();
}

function drawLayers() {
  const list = layers();
  fill(refs.layers, 
    ...list
      .map((layer, index) => {
        const entry = images.get(layer.id);
        return el(
          "div",
          {
            class: `layer${layer.id === ui.selected ? " on" : ""}${layer.visible ? "" : " hidden"}`,
            onclick: () => {
              ui.selected = layer.id;
              draw();
            },
          },
          el("img", { class: "checker", src: entry?.image?.src || "", alt: "" }),
          el("div", { class: "grow" }, el("div", { class: "ellipsis" }, layer.name), el("div", { class: "subtle small" }, `${layer.width}×${layer.height}`)),
          el(
            "button",
            {
              class: "ghost icon",
              title: layer.visible ? "Hide" : "Show",
              onclick: (event) => {
                event.stopPropagation();
                layer.visible = !layer.visible;
                store.save();
                draw();
              },
            },
            icon(layer.visible ? "eye" : "eyeOff"),
          ),
          el(
            "button",
            {
              class: "ghost icon",
              title: "Bring forward",
              disabled: index === list.length - 1,
              onclick: (event) => (event.stopPropagation(), move(index, 1)),
            },
            icon("up"),
          ),
          el(
            "button",
            {
              class: "ghost icon",
              title: "Send backward",
              disabled: index === 0,
              onclick: (event) => (event.stopPropagation(), move(index, -1)),
            },
            icon("down"),
          ),
          el(
            "button",
            {
              class: "ghost icon danger",
              title: "Remove",
              onclick: (event) => {
                event.stopPropagation();
                list.splice(index, 1);
                images.delete(layer.id);
                store.save();
                draw();
              },
            },
            icon("x"),
          ),
        );
      })
      .reverse(),
  );
  if (!list.length) {
    refs.layers.append(el("p", { class: "muted small", style: { padding: "12px" } }, "Add pictures from the Game files tab."));
  }
}

function numberField(label, value, onchange) {
  const input = el("input", { type: "number", value, style: { width: "100%" } });
  input.onchange = () => onchange(Math.round(Number(input.value) || 0));
  return el("label", { class: "field" }, label, input);
}

function drawTools() {
  const layer = selectedLayer();
  const tools = refs.tools;
  if (!layer) {
    fill(tools, el("p", { class: "muted small", style: { padding: "12px" } }, "Pick a layer to move it or remove its background."));
    return;
  }
  const update = () => {
    store.save();
    render();
  };
  const tolerance = el("input", { type: "range", min: 0, max: 140, value: layer.key?.tol ?? 24 });
  tolerance.oninput = () => {
    if (layer.key) {
      layer.key.tol = Number(tolerance.value);
      render();
    }
  };
  tolerance.onchange = () => store.save();
  const [r, g, b] = layer.key?.color || [0, 0, 0];
  fill(tools, 
    el(
      "div",
      { class: "tool-section" },
      el("h3", { class: "ellipsis" }, layer.name),
      el(
        "div",
        { class: "row" },
        numberField("X", layer.x, (value) => ((layer.x = value), update())),
        numberField("Y", layer.y, (value) => ((layer.y = value), update())),
      ),
      el("p", { class: "subtle small", style: { margin: 0 } }, "Drag on the canvas, or use the arrow keys (Shift for 10px)."),
    ),
    el(
      "div",
      { class: "tool-section" },
      el("h3", {}, "Background color"),
      el(
        "div",
        { class: "row" },
        el(
          "button",
          {
            class: ui.picking ? "primary" : "",
            onclick: () => {
              ui.picking = !ui.picking;
              refs.stage.classList.toggle("picking", ui.picking);
              drawTools();
              render();
            },
          },
          icon("pipette"),
          ui.picking ? " Click the color…" : " Pick color",
        ),
        el(
          "button",
          {
            onclick: () => {
              if (images.get(layer.id)?.image) {
                layer.key = { color: colorAt(layer, layer.x, layer.y), tol: layer.key?.tol ?? 24 };
                update();
                drawTools();
              }
            },
          },
          "Use corner",
        ),
        layer.key ? el("span", { class: "swatch", style: { background: `rgb(${r},${g},${b})` } }) : null,
        layer.key
          ? el(
              "button",
              {
                class: "ghost icon",
                title: "Keep the background",
                onclick: () => {
                  layer.key = null;
                  update();
                  drawTools();
                },
              },
              icon("x"),
            )
          : null,
      ),
      layer.key ? el("label", { class: "field" }, "Tolerance", tolerance) : el("p", { class: "subtle small", style: { margin: 0 } }, "For sprites that have a flat background instead of transparency."),
    ),
  );
}

async function save(target) {
  const { canvas, box } = compose(1);
  if (!box) {
    toast("Add a picture first.", { bad: true });
    return;
  }
  const name = refs.name.value.trim() || layers()[0]?.name || "sprite";
  try {
    const file = await invoke("save_png", { name, data: trimmed(canvas).toDataURL("image/png") });
    if (!store.project.outputs.includes(file)) {
      store.project.outputs.push(file);
    }
    if (target === "main") {
      store.project.image = file;
      toast("Saved as the main picture");
    } else {
      store.project.moments[ui.moment].sprites.push(file);
      toast("Saved as a sprite");
    }
    store.save();
  } catch (error) {
    failed(error);
  }
}

function draw() {
  if (!refs) {
    return;
  }
  render().then(() => {
    drawLayers();
    drawTools();
  });
}

export function composerPage() {
  const stage = el("canvas", { class: "stage checker" });
  const empty = el("div", { class: "empty", style: { position: "absolute", inset: 0 } }, el("b", {}, "Build a sprite"), "Add a body, then an expression on top. GARbro keeps each part's offset when it can.");
  const wrap = el("div", { class: "stage-wrap" }, empty, stage);
  const size = el("span", { class: "muted small" });
  const name = el("input", { type: "text", placeholder: "Name", style: { width: "150px" } });
  const layersBox = el("div", { class: "pane-body" });
  const tools = el("div", { class: "pane-body" });
  const moment = momentSelect(ui.moment, (value) => (ui.moment = value));
  const node = el(
    "section",
    {},
    el(
      "div",
      { class: "toolbar" },
      el("h3", {}, "Sprite composer"),
      size,
      el("span", { class: "grow" }),
      name,
      el("button", { onclick: () => save("main") }, "Save as main picture"),
      el("span", { class: "muted small" }, "or sprite for"),
      moment,
      el("button", { class: "primary", onclick: () => save("sprite") }, icon("plus"), " Save sprite"),
    ),
    hint("Stack a body, then an expression on top. Drag a layer to move it (arrow keys for 1px). If a sprite has a flat background, pick its color to remove it. Then save it."),
    el(
      "div",
      { class: "panes", style: { gridTemplateColumns: "280px minmax(0, 1fr) 270px" } },
      el(
        "div",
        { class: "pane" },
        el(
          "div",
          { class: "pane-head" },
          el("h3", { class: "grow" }, "Layers"),
          el(
            "button",
            {
              class: "ghost small",
              onclick: () => {
                store.project.layers = [];
                images.clear();
                ui.selected = null;
                store.save();
                draw();
              },
            },
            "Clear",
          ),
        ),
        layersBox,
      ),
      el("div", { class: "pane" }, wrap),
      el("div", { class: "pane" }, tools),
    ),
  );
  refs = { stage, wrap, size, name, layers: layersBox, tools, empty };
  stage.addEventListener("mousedown", onDown);
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
  new ResizeObserver(() => render()).observe(wrap);
  document.addEventListener("keydown", (event) => {
    if (!node.classList.contains("on") || event.target.closest("input, textarea, select")) {
      return;
    }
    const layer = selectedLayer();
    const steps = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!layer || !steps) {
      return;
    }
    event.preventDefault();
    const amount = event.shiftKey ? 10 : 1;
    layer.x += steps[0] * amount;
    layer.y += steps[1] * amount;
    store.save();
    render();
    drawTools();
  });
  store.on("reset", () => {
    images.clear();
    ui.selected = null;
    draw();
  });
  draw();
  return { node, shown: draw };
}
