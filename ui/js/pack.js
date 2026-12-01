import { fill, EVENTS, hint, LINE_KEY, el, failed, fileUrl, icon, invoke, modal, nowPlaying, pickSave, play, store, toast } from "./lib.js";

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

function pairRow(moment, pair, index) {
  const input = el("input", { type: "text", value: pair.text, placeholder: pair.voice ? "What it says (shown in the bubble)" : "A line" });
  input.oninput = () => {
    pair.text = input.value;
    store.save();
  };
  const playing = pair.voice && nowPlaying() === pair.voice;
  return el(
    "div",
    { class: "pair" },
    pair.voice
      ? el("button", { class: "ghost icon", title: pair.stem || "Play", onclick: () => play(pair.voice, pair.voice) }, icon(playing ? "stop" : "play"))
      : el("span", { class: "subtle", style: { display: "grid", placeItems: "center" } }, icon("quote")),
    input,
    el(
      "button",
      {
        class: "ghost icon danger",
        title: "Remove",
        onclick: () => {
          store.project.moments[moment].pairs.splice(index, 1);
          store.save();
          draw();
        },
      },
      icon("x"),
    ),
  );
}

function momentCard([key, label]) {
  const data = store.project.moments[key];
  const talks = el("input", { type: "checkbox", checked: !store.project.muted.includes(key), title: "Untick to keep it quiet then" });
  talks.onchange = () => {
    store.project.muted = talks.checked ? store.project.muted.filter((item) => item !== key) : [...store.project.muted, key];
    store.save();
  };
  const voices = data.pairs.filter((pair) => pair.voice).length;
  return el(
    "div",
    { class: "card moment" },
    el(
      "div",
      { class: "moment-head" },
      talks,
      el("h3", { class: "grow" }, label),
      el("span", { class: "muted small" }, `${voices} voice${voices === 1 ? "" : "s"} · ${data.pairs.length} line${data.pairs.length === 1 ? "" : "s"}`),
    ),
    HINTS[key] ? el("div", { class: "subtle small" }, HINTS[key]) : null,
    data.pairs.map((pair, index) => pairRow(key, pair, index)),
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
        " Line",
      ),
      el("button", { class: "ghost small", onclick: () => store.emit("show", "voices") }, icon("audio"), " Voices"),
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

function drawChecklist() {
  const project = store.project;
  const moments = Object.values(project.moments);
  const voices = moments.reduce((sum, moment) => sum + moment.pairs.filter((pair) => pair.voice).length, 0);
  const lines = moments.reduce((sum, moment) => sum + moment.pairs.filter((pair) => pair.text.trim()).length, 0) + project.reading.filter((line) => line.trim()).length;
  const sprites = moments.reduce((sum, moment) => sum + moment.sprites.length, 0);
  const item = (ok, text, optional = false) =>
    el("div", { class: `check ${ok ? "ok" : optional ? "maybe" : "todo"}` }, icon(ok ? "check" : optional ? "info" : "x"), text);
  fill(
    refs.checklist,
    item(!!project.image, project.image ? "Main picture" : "Main picture (needed)"),
    item(!!project.name.trim(), project.name.trim() ? `Name: ${project.name.trim()}` : "Name", true),
    item(voices > 0, `${voices} voice${voices === 1 ? "" : "s"}`, true),
    item(lines > 0, `${lines} line${lines === 1 ? "" : "s"}`, true),
    item(sprites > 0, `${sprites} sprite${sprites === 1 ? "" : "s"}`, true),
  );
  refs.send.disabled = !project.image;
}

function draw() {
  if (!refs) {
    return;
  }
  const project = store.project;
  drawChecklist();
  fill(refs.picture, 
    project.image ? el("img", { src: fileUrl(project.image), alt: "" }) : el("div", { class: "muted small", style: { padding: "20px", textAlign: "center" } }, "No main picture yet"),
  );
  refs.name.value = project.name;
  refs.height.value = project.height;
  refs.heightText.textContent = `${project.height}px`;
  refs.volume.value = project.volume;
  refs.volumeText.textContent = `${project.volume}%`;
  fill(refs.moments, ...EVENTS.map(momentCard), readingCard());
}

export function packPage() {
  const picture = el("div", { class: "main-pic checker", title: "Change the main picture", style: { cursor: "pointer" } });
  picture.onclick = pickMain;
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
  const checklist = el("div", { class: "checklist" });
  const shioriNote = el("div", { class: "subtle small" });
  const send = el("button", { class: "primary big", onclick: sendToShiori }, icon("send"), " Send to Shiori");
  const node = el(
    "section",
    {},
    el(
      "div",
      { class: "pane-body" },
      hint("Give your mascot a name, check what it says in each moment, then press Send to Shiori. Voices go with lines in order: the 1st voice of a moment says its 1st line."),
      el(
        "div",
        { class: "pack-top" },
        el("div", { style: { display: "grid", gap: "8px" } }, picture, el("button", { class: "small", onclick: pickMain }, "Change picture")),
        el(
          "div",
          { class: "pack-fields" },
          el("h2", {}, "Your mascot"),
          el("label", { class: "field" }, "Name", name),
          el("label", { class: "field" }, el("span", {}, "Height on the desktop ", heightText), height),
          el("label", { class: "field" }, el("span", {}, "Voice volume ", volumeText), volume),
          checklist,
          el(
            "div",
            { class: "row wrap" },
            send,
            el("button", { onclick: exportPack }, icon("download"), " Save as file…"),
          ),
          shioriNote,
        ),
      ),
      moments,
    ),
  );
  refs = { picture, name, height, heightText, volume, volumeText, moments, checklist, shioriNote, send };
  refreshShiori();
  store.on("project", drawChecklist);
  store.on("reset", draw);
  store.on("playing", () => node.classList.contains("on") && draw());
  draw();
  return { node, shown: draw };
}
