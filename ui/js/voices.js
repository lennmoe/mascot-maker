import { fill, allEntries, askText, hint, eventLabel, el, failed, icon, inBox, invoke, keepVoice, listen, nowPlaying, play, stemOf, store, toast, virtualList } from "./lib.js";

const ui = { group: null, query: "", withText: false, voices: [], groups: [], visible: [], finding: false };
let refs = null;

function prefixOf(name) {
  let stem = stemOf(name).toLowerCase();
  for (let i = 0; i < 2; i += 1) {
    stem = stem.replace(/[_\-\s.]*\d+[a-z]?$/, "");
  }
  if (stem) {
    return stem;
  }
  const parts = name.split("/");
  return parts.length > 1 ? parts[parts.length - 2].toLowerCase() : "other";
}

function collect() {
  const links = store.project.links;
  ui.voices = allEntries("audio").map(({ source, entry }) => {
    const stem = stemOf(entry[0]).toLowerCase();
    return { source, entry, stem, group: prefixOf(entry[0]), link: links[stem] || null };
  });
  const groups = new Map();
  for (const voice of ui.voices) {
    const group = groups.get(voice.group) || { key: voice.group, count: 0, lines: 0, speakers: new Map() };
    group.count += 1;
    if (voice.link) {
      group.lines += 1;
      if (voice.link.speaker) {
        group.speakers.set(voice.link.speaker, (group.speakers.get(voice.link.speaker) || 0) + 1);
      }
    }
    groups.set(voice.group, group);
  }
  ui.groups = [...groups.values()]
    .map((group) => {
      const top = [...group.speakers.entries()].sort((a, b) => b[1] - a[1])[0];
      return { ...group, speaker: top && top[1] * 2 >= group.lines ? top[0] : "" };
    })
    .sort((a, b) => b.count - a.count);
}

function labelOf(group) {
  return store.project.groupNames[group.key] || group.speaker || group.key;
}

function usedIn(stem) {
  const found = [];
  for (const [moment, data] of Object.entries(store.project.moments)) {
    if (data.pairs.some((pair) => pair.stem && pair.stem.toLowerCase() === stem)) {
      found.push(moment);
    }
  }
  return found;
}

function filtered() {
  const query = ui.query.toLowerCase();
  return ui.voices.filter((voice) => {
    if (ui.group && voice.group !== ui.group) {
      return false;
    }
    if (ui.withText && !voice.link) {
      return false;
    }
    if (!query) {
      return true;
    }
    return voice.stem.includes(query) || (voice.link && (voice.link.text.toLowerCase().includes(query) || voice.link.speaker.toLowerCase().includes(query)));
  });
}

async function listen_(voice) {
  try {
    const reply = await invoke("preview", { source: voice.source.path, entry: voice.entry[0], kind: "audio" });
    play(reply.file, voice.stem);
  } catch (error) {
    failed(error);
  }
}

function voiceRow(voice) {
  const used = usedIn(voice.stem);
  const playing = nowPlaying() === voice.stem;
  return el(
    "div",
    { class: `voice${playing ? " on" : ""}` },
    el("button", { class: "ghost icon", title: "Play", onclick: () => listen_(voice) }, icon(playing ? "stop" : "play")),
    el(
      "div",
      { style: { minWidth: 0 } },
      el(
        "div",
        { class: "said ellipsis", title: voice.link?.text || "" },
        voice.link ? [voice.link.speaker ? el("b", {}, `${voice.link.speaker} `) : null, voice.link.text] : el("span", { class: "subtle" }, "No line found"),
      ),
      el(
        "div",
        { class: "row" },
        el("span", { class: "stem ellipsis" }, voice.entry[0]),
        used.length ? el("span", { class: "used" }, `in ${used.map(eventLabel).join(", ")}`) : null,
        inBox(voice.stem) ? el("span", { class: "used" }, "in the box") : null,
      ),
    ),
    inBox(voice.stem)
      ? el("button", { class: "small", disabled: true }, icon("check"), " In box")
      : el("button", { class: "small", onclick: () => keepVoice(voice.source, voice.entry).then(drawList).catch(failed) }, icon("plus"), " Add"),
  );
}

function drawGroups() {
  const total = ui.voices.length;
  const item = (key, label, count, sub) =>
    el(
      "div",
      {
        class: `group${ui.group === key ? " on" : ""}`,
        onclick: () => {
          ui.group = key;
          drawGroups();
          drawList();
        },
        ondblclick: key ? () => rename(key) : null,
        title: key ? "Double-click to rename" : "",
      },
      icon(key ? "user" : "audio"),
      el("div", { style: { minWidth: 0 } }, el("div", { class: "ellipsis" }, label), sub ? el("div", { class: "subtle small ellipsis" }, sub) : null),
      el("span", { class: "n" }, count.toLocaleString()),
    );
  fill(refs.groups, 
    total ? item(null, "All voices", total, "") : el("div", { class: "empty" }, el("b", {}, "No sounds yet"), "Open a game in Game files first."),
    ...ui.groups.map((group) => item(group.key, labelOf(group), group.count, labelOf(group) !== group.key ? group.key : "")),
  );
}

async function rename(key) {
  const group = ui.groups.find((item) => item.key === key);
  const name = await askText("Name this character", labelOf(group));
  if (name === null) {
    return;
  }
  if (name.trim()) {
    store.project.groupNames[key] = name.trim();
  } else {
    delete store.project.groupNames[key];
  }
  store.save();
  drawGroups();
}

function drawList() {
  ui.visible = filtered();
  refs.list.set(ui.visible);
  const linked = Object.keys(store.project.links).length;
  refs.stats.textContent = ui.voices.length ? `${ui.visible.length.toLocaleString()} shown · ${linked.toLocaleString()} lines found` : "";
}

async function findLines() {
  const scripts = allEntries("script").map(({ source, entry }) => [source.path, entry[0], entry[1]]);
  if (!scripts.length) {
    toast("No script files in this game. Lines can't be found, but you can still type them in the Mascot tab.", { bad: true });
    return;
  }
  ui.finding = true;
  refs.find.disabled = true;
  const stop = await listen("lines-progress", ({ payload }) => {
    refs.find.textContent = `Reading scripts… ${payload.done}/${payload.total}`;
  });
  try {
    const stems = [...new Set(ui.voices.map((voice) => voice.stem))];
    const reply = await invoke("find_lines", { scripts, stems });
    store.project.links = reply.lines;
    store.save();
    collect();
    drawGroups();
    drawList();
    const count = Object.keys(reply.lines).length;
    toast(count ? `Found lines for ${count.toLocaleString()} voices in ${reply.read} scripts` : "No lines found. The scripts may be compiled.", { bad: !count });
  } catch (error) {
    failed(error);
  } finally {
    stop();
    ui.finding = false;
    refs.find.disabled = false;
    fill(refs.find, icon("quote"), " Find lines in scripts");
  }
}

function refresh() {
  collect();
  if (ui.group && !ui.groups.some((group) => group.key === ui.group)) {
    ui.group = null;
  }
  drawGroups();
  drawList();
}

export function voicesPage() {
  const find = el("button", { class: "primary" }, icon("quote"), " Find lines in scripts");
  const search = el("input", { type: "search", placeholder: "Search voice or line", style: { width: "220px" } });
  const only = el("input", { type: "checkbox" });
  const addText = el("input", { type: "checkbox", checked: store.project.addText });
  const stats = el("span", { class: "muted small" });
  const groups = el("div", { class: "pane-body" });
  const listBox = el("div", { class: "pane-body" });
  const node = el(
    "section",
    {},
    el(
      "div",
      { class: "toolbar" },
      find,
      stats,
      el("span", { class: "grow" }),
      el("label", { class: "row small muted" }, only, "Only with a line"),
      search,
    ),
    hint("Click “Find lines in scripts” once. Then pick a character, play voices, and add the ones you like to the box. In Finish & send, drag them onto the moments. Double-click a character to rename it."),
    el(
      "div",
      { class: "panes", style: { gridTemplateColumns: "260px minmax(0, 1fr)" } },
      el("div", { class: "pane" }, el("div", { class: "pane-head" }, el("h3", {}, "Characters")), groups),
      el(
        "div",
        { class: "pane" },
        el(
          "div",
          { class: "pane-head" },
          el("span", { class: "grow" }),
          el("label", { class: "row small muted", title: "The line found in the scripts becomes what the mascot says" }, addText, "with its line"),
        ),
        listBox,
      ),
    ),
  );
  refs = { find, stats, groups, list: virtualList(listBox, 52, voiceRow) };
  find.onclick = findLines;
  search.oninput = () => {
    ui.query = search.value.trim();
    drawList();
  };
  only.onchange = () => {
    ui.withText = only.checked;
    drawList();
  };
  addText.onchange = () => {
    store.project.addText = addText.checked;
    store.save();
  };
  store.on("sources", refresh);
  store.on("reset", () => {
    addText.checked = store.project.addText;
    refresh();
  });
  store.on("playing", () => refs.list.redraw());
  refresh();
  return { node, shown: refresh };
}
