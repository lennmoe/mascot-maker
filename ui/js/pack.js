import { fill, EVENTS, LINE_KEY, el, failed, fileUrl, icon, invoke, modal, nowPlaying, pickSave, play, store, toast } from "./lib.js";

const HINTS = {
  start: "{name} becomes the VN's title.",
  section: "{section} becomes its name.",
};

let refs = null;

function pictures() {
  const project = store.project;
  const all = [...project.outputs, ...Object.values(project.moments).flatMap((moment) => moment.sprites)];
  return [...new Set(all)];
}

function pickMain() {
  const files = pictures();
  modal((box, close) => {
    box.append(
      el("h2", {}, "Main picture"),
      files.length
        ? el(
            "div",
            { class: "pick-grid" },
            files.map((file) =>
              el(
                "div",
                {
                  class: "thumb checker",
                  onclick: () => {
                    store.project.image = file;
                    store.save();
                    close();
                    draw();
                  },
                },
                el("img", { src: fileUrl(file), alt: "" }),
              ),
            ),
          )
        : el("p", { class: "muted" }, "Save a picture from the Sprites tab, or use “Use as main picture” on any game picture."),
      el("div", { class: "row", style: { justifyContent: "flex-end" } }, el("button", { onclick: close }, "Close")),
    );
  });
}

const GUESSES = [
  ["back", ["おかえり", "お帰り", "戻ってきた", "待ってた", "待ってました"], ["welcome back", "you're back", "you came back"]],
  ["stop", ["おやすみ", "さようなら", "さよなら", "またね", "また明日", "じゃあね", "じゃあな", "お疲れ", "おつかれ", "バイバイ"], ["goodbye", "good night", "bye", "see you"]],
  ["start", ["おはよう", "こんにちは", "こんばんは", "よろしく", "ようこそ", "はじめまして", "始めよう", "始めましょう", "いらっしゃい"], ["hello", "good morning", "good evening", "welcome", "nice to meet you", "let's begin", "let's start"]],
  ["screenshot", ["写真", "撮", "カメラ", "チーズ"], ["photo", "picture", "camera", "cheese"]],
  ["poke", ["きゃっ", "きゃあ", "ひゃっ", "ひゃん", "触", "さわら", "さわっ", "くすぐ", "やめて", "なにするの", "何するの", "えっち", "いたっ", "痛い"], ["stop it", "don't touch", "eek", "kyaa", "ouch"]],
  ["idle", ["暇", "ひま", "退屈", "眠い", "ねむい", "ふわぁ", "どうしたの"], ["bored", "sleepy", "are you there"]],
  ["section", ["次の章", "新しい章", "いよいよ"], ["next chapter", "new chapter"]],
];

function guessMoment(text) {
  const line = (text || "").toLowerCase();
  if (!line.trim()) {
    return null;
  }
  for (const [moment, japanese, english] of GUESSES) {
    if (japanese.some((word) => line.includes(word))) {
      return moment;
    }
    if (english.some((word) => new RegExp(`(^|[^a-z])${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}([^a-z]|$)`).test(line))) {
      return moment;
    }
  }
  return null;
}

function autoSort() {
  const project = store.project;
  const kept = [];
  let moved = 0;
  for (const item of project.box) {
    const moment = guessMoment(item.text);
    if (moment) {
      project.moments[moment].pairs.push(item);
      moved += 1;
    } else {
      kept.push(item);
    }
  }
  project.box = kept;
  store.save();
  draw();
  toast(
    moved
      ? `Sorted ${moved} voice${moved === 1 ? "" : "s"}${kept.length ? `. ${kept.length} had no clear moment and stay in the box` : ""}.`
      : "No line clearly fits a moment. Drag them by hand.",
    { bad: !moved },
  );
}

function listOf(key) {
  return key === "box" ? store.project.box : store.project.moments[key].pairs;
}

function moveVoice(from, index, to, at = null) {
  const source = listOf(from);
  const target = listOf(to);
  let place = at === null ? target.length : at;
  if (from === to && (place === index || place === index + 1)) {
    return;
  }
  const [item] = source.splice(index, 1);
  if (!item) {
    return;
  }
  if (from === to && place > index) {
    place -= 1;
  }
  target.splice(Math.min(place, target.length), 0, item);
  store.save();
  draw();
}

function dropPlace(zone, x, y) {
  const row = document.elementFromPoint(x, y)?.closest("[data-at]");
  if (!row || !zone.contains(row)) {
    return { row: null, at: null, after: false };
  }
  const box = row.getBoundingClientRect();
  const after = y > box.top + box.height / 2;
  return { row, at: Number(row.dataset.at) + (after ? 1 : 0), after };
}

function draggable(node, from, index) {
  node.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || event.target.closest("button, input, textarea, select")) {
      return;
    }
    const [startX, startY] = [event.clientX, event.clientY];
    let ghost = null;
    let over = null;
    let place = { row: null, at: null, after: false };
    const mark = (next) => {
      place.row?.classList.remove("drop-before", "drop-after");
      place = next;
      place.row?.classList.add(place.after ? "drop-after" : "drop-before");
    };
    const move = (moved) => {
      if (!ghost) {
        if (Math.hypot(moved.clientX - startX, moved.clientY - startY) < 5) {
          return;
        }
        ghost = node.cloneNode(true);
        ghost.classList.add("drag-ghost");
        ghost.style.width = `${node.offsetWidth}px`;
        document.body.append(ghost);
        node.classList.add("dragging");
        document.body.classList.add("is-dragging");
      }
      ghost.style.transform = `translate(${moved.clientX + 10}px, ${moved.clientY + 6}px)`;
      const target = document.elementFromPoint(moved.clientX, moved.clientY)?.closest("[data-drop]") || null;
      if (target !== over) {
        over?.classList.remove("drop-on");
        over = target;
        over?.classList.add("drop-on");
      }
      mark(over ? dropPlace(over, moved.clientX, moved.clientY) : { row: null, at: null, after: false });
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (!ghost) {
        return;
      }
      ghost.remove();
      node.classList.remove("dragging");
      document.body.classList.remove("is-dragging");
      over?.classList.remove("drop-on");
      const at = place.at;
      mark({ row: null, at: null, after: false });
      if (over) {
        moveVoice(from, index, over.dataset.drop, at);
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  });
  return node;
}

function playButton(item) {
  const playing = nowPlaying() === item.voice;
  return el("button", { class: "ghost icon", title: item.stem || "Play", onclick: () => play(item.voice, item.voice) }, icon(playing ? "stop" : "play"));
}

function boxItem(item, index) {
  return draggable(
    el(
      "div",
      { class: "vchip", title: "Drag onto a moment", "data-at": index },
      playButton(item),
      el(
        "div",
        { class: "vchip-text" },
        el("div", { class: "ellipsis" }, item.speaker ? el("b", {}, `${item.speaker} `) : null, item.text || el("span", { class: "subtle" }, "No line")),
        el("div", { class: "stem ellipsis" }, item.stem),
      ),
      el(
        "button",
        {
          class: "ghost icon danger",
          title: "Take out of the box",
          onclick: () => {
            store.project.box.splice(index, 1);
            store.save();
            draw();
          },
        },
        icon("x"),
      ),
    ),
    "box",
    index,
  );
}

function pairRow(moment, pair, index) {
  const input = el("input", { type: "text", value: pair.text, placeholder: pair.voice ? "What it says (shown in the bubble)" : "A line" });
  input.oninput = () => {
    pair.text = input.value;
    store.save();
  };
  const remove = () => {
    if (pair.voice) {
      moveVoice(moment, index, "box");
      return;
    }
    store.project.moments[moment].pairs.splice(index, 1);
    store.save();
    draw();
  };
  const row = el(
    "div",
    { class: `pair${pair.voice ? " voiced" : ""}`, title: pair.voice ? "Drag to reorder, move to another moment, or back to the box" : "", "data-at": index },
    pair.voice ? playButton(pair) : el("span", { class: "subtle", style: { display: "grid", placeItems: "center" } }, icon("quote")),
    input,
    el("button", { class: "ghost icon danger", title: pair.voice ? "Back to the box" : "Remove", onclick: remove }, icon("x")),
  );
  return pair.voice ? draggable(row, moment, index) : row;
}

function momentCard([key, label]) {
  const data = store.project.moments[key];
  const talks = el("input", { type: "checkbox", checked: !store.project.muted.includes(key), title: "Untick to keep it quiet then" });
  talks.onchange = () => {
    store.project.muted = talks.checked ? store.project.muted.filter((item) => item !== key) : [...store.project.muted, key];
    store.save();
    draw();
  };
  const voices = data.pairs.filter((pair) => pair.voice).length;
  return el(
    "div",
    { class: `card moment${talks.checked ? "" : " quiet"}`, "data-drop": key },
    el(
      "div",
      { class: "moment-head" },
      talks,
      el("h3", { class: "grow" }, label),
      el("span", { class: "muted small" }, voices ? `${voices} voice${voices === 1 ? "" : "s"}` : ""),
    ),
    HINTS[key] ? el("div", { class: "subtle small" }, HINTS[key]) : null,
    data.pairs.length ? data.pairs.map((pair, index) => pairRow(key, pair, index)) : el("div", { class: "drop-hint" }, "Drop voices here"),
    el(
      "div",
      { class: "row" },
      el(
        "button",
        {
          class: "ghost small",
          onclick: () => {
            data.pairs.push({ voice: null, text: "" });
            store.save();
            draw();
          },
        },
        icon("plus"),
        " Line without voice",
      ),
    ),
    data.sprites.length
      ? el(
          "div",
          { class: "sprites" },
          data.sprites.map((file, index) =>
            el(
              "div",
              { class: "thumb checker", title: "Shown while it talks" },
              el("img", { src: fileUrl(file), alt: "" }),
              el(
                "button",
                {
                  onclick: () => {
                    data.sprites.splice(index, 1);
                    store.save();
                    draw();
                  },
                },
                icon("x"),
              ),
            ),
          ),
        )
      : null,
  );
}

function readingCard() {
  const area = el("textarea", { rows: 4, placeholder: "One line per row" }, store.project.reading.join("\n"));
  area.oninput = () => {
    store.project.reading = area.value.split("\n");
    store.save();
  };
  return el(
    "div",
    { class: "card moment" },
    el("div", { class: "moment-head" }, el("h3", { class: "grow" }, "About the VN you're reading")),
    el("div", { class: "subtle small" }, "{name}: the VN · {total}: time on it · {session}: this session. No voice for these."),
    area,
  );
}

export function payload() {
  const project = store.project;
  const lines = { reading: project.reading.map((line) => line.trim()).filter(Boolean) };
  const voices = {};
  const sprites = {};
  for (const [key] of EVENTS) {
    const data = project.moments[key];
    const voiced = data.pairs.filter((pair) => pair.voice);
    const plain = data.pairs.filter((pair) => !pair.voice && pair.text.trim());
    lines[LINE_KEY[key]] = [...voiced.map((pair) => pair.text.trim() || "…"), ...plain.map((pair) => pair.text.trim())];
    voices[key] = voiced.map((pair) => pair.voice);
    sprites[key] = data.sprites;
  }
  return {
    name: project.name,
    height: project.height,
    volume: project.volume,
    image: project.image,
    muted: project.muted,
    lines,
    voices,
    sprites,
  };
}

async function exportPack() {
  const project = store.project;
  if (!project.image) {
    toast("Pick a main picture first.", { bad: true });
    return;
  }
  const name = project.name.trim() || "mascot";
  const dest = await pickSave("Save the mascot", `${name}.shiorimascot`, [{ name: "Shiori mascot", extensions: ["shiorimascot"] }]);
  if (!dest) {
    return;
  }
  const path = dest.toLowerCase().endsWith(".shiorimascot") ? dest : `${dest}.shiorimascot`;
  try {
    const counts = await invoke("export_pack", { project: payload(), dest: path });
    const skipped = counts.skipped.length ? ` · ${counts.skipped.length} skipped` : "";
    toast(`Saved with ${counts.voices} voice${counts.voices === 1 ? "" : "s"} and ${counts.sprites} sprite${counts.sprites === 1 ? "" : "s"}${skipped}`, {
      action: { label: "Show", run: () => invoke("reveal", { path }).catch(failed) },
    });
  } catch (error) {
    failed(error);
  }
}

let shiori = { found: false, path: null };

async function refreshShiori() {
  shiori = await invoke("shiori_status").catch(() => ({ found: false, path: null }));
  drawShiori();
}

function drawShiori() {
  if (!refs) {
    return;
  }
  fill(
    refs.shioriNote,
    shiori.found
      ? ["Opens Shiori RPC and adds the mascot to your desktop. Needs Shiori RPC 3.1 or newer. ", el("a", { href: "#", onclick: (event) => (event.preventDefault(), findShiori()) }, "Change")]
      : ["Shiori RPC wasn't found. ", el("a", { href: "#", onclick: (event) => (event.preventDefault(), findShiori()) }, "Find shiori.exe…")],
  );
}

async function findShiori() {
  const path = await window.__TAURI__.dialog.open({ title: "Find shiori.exe", filters: [{ name: "Shiori RPC", extensions: ["exe"] }] });
  if (path) {
    shiori = await invoke("set_shiori_path", { path }).catch((error) => (failed(error), shiori));
    drawShiori();
  }
}

async function sendToShiori() {
  const project = store.project;
  if (!project.image) {
    toast("Pick a main picture first.", { bad: true });
    return;
  }
  if (!shiori.found) {
    await findShiori();
    if (!shiori.found) {
      return;
    }
  }
  refs.send.disabled = true;
  try {
    const counts = await invoke("send_to_shiori", { project: { ...payload(), name: project.name.trim() || "mascot" } });
    toast(`Sent to Shiori with ${counts.voices} voice${counts.voices === 1 ? "" : "s"} and ${counts.sprites} sprite${counts.sprites === 1 ? "" : "s"}`);
  } catch (error) {
    failed(error);
  } finally {
    refs.send.disabled = false;
  }
}

function draw() {
  if (!refs) {
    return;
  }
  const project = store.project;
  fill(refs.picture, project.image ? el("img", { src: fileUrl(project.image), alt: "" }) : el("span", { class: "subtle", title: "Pick a main picture" }, icon("image")));
  refs.name.value = project.name;
  refs.height.value = project.height;
  refs.heightText.textContent = `${project.height}px`;
  refs.volume.value = project.volume;
  refs.volumeText.textContent = `${project.volume}%`;
  refs.send.disabled = !project.image;
  refs.send.title = project.image ? "" : "Pick a main picture first";
  refs.boxCount.textContent = project.box.length ? String(project.box.length) : "";
  fill(
    refs.box,
    project.box.length
      ? project.box.map(boxItem)
      : el("div", { class: "empty small" }, el("b", {}, "The box is empty"), "Add voices in Pick voices. They land here, ready to drag onto a moment."),
  );
  fill(refs.moments, ...EVENTS.map(momentCard), readingCard());
}

export function packPage() {
  const picture = el("button", { class: "pack-pic checker", title: "Change the main picture", onclick: pickMain });
  const name = el("input", { type: "text", placeholder: "Mascot name", maxLength: 40 });
  name.oninput = () => {
    store.project.name = name.value;
    store.save();
  };
  const height = el("input", { type: "range", min: 120, max: 700, step: 10 });
  const heightText = el("span", { class: "muted small" });
  height.oninput = () => {
    store.project.height = Number(height.value);
    heightText.textContent = `${height.value}px`;
    store.save();
  };
  const volume = el("input", { type: "range", min: 0, max: 100, step: 5 });
  const volumeText = el("span", { class: "muted small" });
  volume.oninput = () => {
    store.project.volume = Number(volume.value);
    volumeText.textContent = `${volume.value}%`;
    store.save();
  };
  const moments = el("div", { class: "moments" });
  const box = el("div", { class: "box-list" });
  const boxCount = el("span", { class: "n" });
  const shioriNote = el("div", { class: "subtle small" });
  const send = el("button", { class: "primary", onclick: sendToShiori }, icon("send"), " Send to Shiori");
  const node = el(
    "section",
    {},
    el(
      "div",
      { class: "pack-head" },
      picture,
      el(
        "div",
        { class: "pack-fields" },
        name,
        el("label", { class: "slider" }, el("span", {}, "Size ", heightText), height),
        el("label", { class: "slider" }, el("span", {}, "Volume ", volumeText), volume),
      ),
      el("span", { class: "grow" }),
      el("div", { class: "pack-send" }, el("div", { class: "row" }, el("button", { onclick: exportPack }, icon("download"), " Save as file"), send), shioriNote),
    ),
    el(
      "div",
      { class: "pack-body" },
      el(
        "div",
        { class: "pane box-pane", "data-drop": "box" },
        el(
          "div",
          { class: "pane-head" },
          el("h3", {}, "Box"),
          boxCount,
          el("span", { class: "grow" }),
          el("button", { class: "ghost small", title: "Put each voice in the moment its line fits", onclick: autoSort }, "Sort for me"),
        ),
        el("div", { class: "subtle small box-tip" }, "Drag a voice onto a moment. The 1st voice of a moment says its 1st line."),
        box,
      ),
      el("div", { class: "pane-body" }, moments),
    ),
  );
  refs = { picture, name, height, heightText, volume, volumeText, moments, box, boxCount, shioriNote, send };
  refreshShiori();
  store.on("reset", draw);
  store.on("playing", () => node.classList.contains("on") && draw());
  draw();
  return { node, shown: draw };
}
