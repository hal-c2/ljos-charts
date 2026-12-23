// Runs the scenarios of features/ on the desktop and on the web.
//
// usage: node features/run.mjs [--platform native|web|both] [-n name] [file.feature…]
//
// Each scenario runs once per platform it is for: both, unless it is tagged
// @native-only or @web-only. The desktop runs through the `drive` binary
// (input and time through a window off-screen); the web through Chromium on
// the demos as Vite serves them. Both get the same steps, so a scenario
// that passes on one and fails on the other is a difference between them.
//
// DECISION: a small Gherkin reader of our own, for the subset these files
// use (Feature, Rule, Background, Scenario, Scenario Outline, Examples, doc
// strings, tables, tags), so the runner needs nothing beyond the web app's
// own packages.
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, relative, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const qmlDir = join(root, "demos/qml");

// ---------------------------------------------------------------- Gherkin

function parse(file) {
  const lines = readFileSync(file, "utf8").split("\n");
  const scenarios = [];
  let feature = "";
  let tags = [];
  let featureTags = [];
  let ruleTags = [];
  let background = [];
  // The Feature's own Background, which every Rule's scenarios run first,
  // before the Rule's.
  let featureBackground = null;
  let inBackground = false;
  let current = null;
  let examplesFor = null;
  let header = null;
  let lastStep = null;
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const line = raw.trim();
    if (line.startsWith("#") || line === "") continue;
    if (line.startsWith('"""')) {
      const indent = raw.indexOf('"""');
      const body = [];
      for (i++; i < lines.length && !lines[i].trim().startsWith('"""'); i++) body.push(lines[i].slice(indent));
      lastStep.doc = body.join("\n");
      continue;
    }
    if (line.startsWith("|")) {
      const cells = line.slice(1, -1).split("|").map((c) => c.trim());
      if (examplesFor) {
        if (!header) header = cells;
        else examplesFor.rows.push(Object.fromEntries(header.map((h, k) => [h, cells[k]])));
      } else {
        (lastStep.table ??= []).push(cells);
      }
      continue;
    }
    if (line.startsWith("@")) {
      tags = tags.concat(line.split(/\s+/));
      continue;
    }
    const kw = /^(Feature|Rule|Background|Scenario Outline|Scenario|Examples):\s*(.*)$/.exec(line);
    if (kw) {
      const [, k, name] = kw;
      examplesFor = null;
      header = null;
      if (k === "Feature") {
        feature = name;
        featureTags = tags;
      } else if (k === "Rule") {
        ruleTags = tags;
        featureBackground ??= background;
        background = featureBackground.slice();
      } else if (k === "Background") {
        inBackground = true;
        background = background.slice();
      } else if (k === "Examples") {
        examplesFor = current;
        current.rows ??= [];
      } else {
        inBackground = false;
        current = { feature, name, file, line: i + 1, tags: [...featureTags, ...ruleTags, ...tags], background, steps: [], outline: k === "Scenario Outline" };
        scenarios.push(current);
      }
      tags = [];
      continue;
    }
    const step = /^(Given|When|Then|And|But)\s+(.*)$/.exec(line);
    if (step) {
      lastStep = { text: step[2], line: i + 1 };
      if (inBackground) background.push(lastStep);
      else current.steps.push(lastStep);
      continue;
    }
    // Free text under a Feature or Rule.
  }
  const out = [];
  for (const s of scenarios) {
    if (!s.outline) {
      out.push({ ...s, steps: [...s.background, ...s.steps] });
      continue;
    }
    for (const row of s.rows ?? []) {
      const fill = (t) => t?.replace(/<([^>]+)>/g, (m, k) => (k in row ? row[k] : m));
      out.push({
        ...s,
        name: fill(s.name) + ` (${Object.values(row).join(", ")})`,
        steps: [...s.background, ...s.steps].map((st) => ({ ...st, text: fill(st.text), doc: fill(st.doc), table: st.table?.map((r) => r.map(fill)) })),
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------- drivers

/// The desktop: the `drive` binary, one step a line each way.
class Native {
  static async open(scene, settings) {
    const bin = join(target, "debug/drive");
    const args = [qmlDir, `${scene}.qml`, "640", "400", ...Object.entries(settings).map(([k, v]) => `${k}=${v}`)];
    const child = spawn(bin, args, { stdio: ["pipe", "pipe", "pipe"], env: process.env });
    const d = new Native();
    d.child = child;
    d.stderr = "";
    child.stderr.on("data", (b) => (d.stderr += b));
    d.lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    return d;
  }
  async step(s) {
    this.child.stdin.write(JSON.stringify(s) + "\n");
    const { value, done } = await this.lines.next();
    if (done) throw new Error(`drive ended: ${this.stderr.trim()}`);
    const a = JSON.parse(value);
    if ("error" in a) throw new Error(a.error);
    return a.ok;
  }
  async close() {
    this.child.stdin.end();
    await new Promise((r) => this.child.on("close", r));
  }
}

/// The web: the same steps on a page of the demo in Chromium.
class Web {
  static async open(scene, settings, env) {
    const page = await env.browser.newPage({
      viewport: { width: 720, height: 480 },
      colorScheme: settings.dark ? "dark" : "light",
      reducedMotion: settings.reducedMotion ? "reduce" : "no-preference",
    });
    const d = new Web();
    d.page = page;
    d.problems = [];
    d.logged = [];
    page.on("pageerror", (e) => d.problems.push(e.message));
    page.on("console", (m) => m.type() === "warning" && d.logged.push(m.text()));
    // Time on the page moves only when a step says so, as the native driver
    // steps it: a real wait would read the frame a loaded machine reached.
    const q = new URLSearchParams({ scene, ...settings, clock: "manual" });
    const lost = [];
    page.on("requestfailed", (r) => lost.push(`${r.url()}: ${r.failure()?.errorText}`));
    await page.goto(`${env.url}/?${q}`);
    await page.waitForFunction(() => window.ready, null, { timeout: 30000 }).catch((e) => {
      // A module that did not arrive leaves the page waiting for good.
      throw new Error([`the page did not get ready: ${e.message}`, ...d.problems, ...lost.slice(0, 5)].join("\n"));
    });
    d.box = await page.locator("#app").boundingBox();
    return d;
  }
  async step(s) {
    const { page, box } = this;
    const at = (p) => [box.x + p[0], box.y + p[1]];
    if (s.move) return page.mouse.move(...at(s.move)).then(() => null);
    if (s.press) return page.mouse.move(...at(s.press)).then(() => page.mouse.down()).then(() => null);
    if (s.release) return page.mouse.move(...at(s.release)).then(() => page.mouse.up()).then(() => null);
    if (s.wheel) {
      await page.mouse.move(...at(s.wheel));
      // One notch is 100 pixels of deltaY in Chromium; up is negative.
      await page.mouse.wheel(0, -100 * s.wheel[2]);
      return null;
    }
    if (s.leave) return page.mouse.move(box.x + box.width + 40, box.y + box.height + 40).then(() => null);
    if (s.key) return page.keyboard.press(/^(Left|Right|Up|Down)$/.test(s.key) ? `Arrow${s.key}` : s.key).then(() => null);
    if (s.logged) {
      // What the page logged arrives in order, so a mark of our own is behind it all.
      const marked = page.waitForEvent("console", (m) => m.text() === "mark");
      await page.evaluate(() => console.debug("mark"));
      await marked;
      return this.logged.splice(0);
    }
    if (s.spoken) {
      // What Chromium hands a screen reader, not the attributes it is made of.
      const cdp = await page.context().newCDPSession(page);
      const { result } = await cdp.send("Runtime.evaluate", { expression: "window.scene.chart.$node" });
      const { nodes } = await cdp.send("Accessibility.getPartialAXTree", { objectId: result.objectId, fetchRelatives: false });
      const [n] = nodes;
      await cdp.detach();
      if (!n || n.ignored) return null;
      const focus = n.properties?.some((p) => p.name === "focused" && p.value.value) ?? false;
      return { role: n.role?.value, name: n.name?.value ?? "", description: n.description?.value ?? "", focus };
    }
    if (s.advance != null) return page.evaluate((ms) => window.clock.advance(ms), s.advance).then(() => null);
    if (s.call) {
      return page.evaluate(([name, args]) => {
        const v = window.scene.chart[name](...args);
        return v === undefined ? null : v;
      }, [s.call, s.args ?? []]);
    }
    if (s.read) {
      return page.evaluate((path) => {
        const v = path.split(".").reduce((o, k) => o?.[k], window.scene);
        return v === undefined ? null : Array.isArray(v) ? Array.from(v) : v;
      }, s.read);
    }
    if (s.write) {
      return page.evaluate(([path, v]) => {
        const keys = path.split(".");
        const last = keys.pop();
        keys.reduce((o, k) => o[k], window.scene)[last] = v;
      }, [s.write, s.value]).then(() => null);
    }
    if (s.events) {
      return page.evaluate(() => {
        const m = window.scene.events;
        return Array.from({ length: m.count }, (_, i) => m.get(i));
      });
    }
    throw new Error(`no such step: ${JSON.stringify(s)}`);
  }
  async close() {
    if (this.problems.length) throw new Error(`the page complained: ${this.problems.join("; ")}`);
    await this.page.close();
  }
}

// ---------------------------------------------------------------- steps

const json = (t) => JSON.parse(t);
const close = (a, b) => {
  // describe() leaves out what a part has not, so null is "not there" too.
  if (b === null) return a == null;
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(b));
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => close(x, b[i]));
  if (a && b && typeof a === "object" && typeof b === "object") return Object.keys(b).every((k) => close(a[k], b[k]));
  return a === b;
};
const expect = (ok, msg) => {
  if (!ok) throw new Error(msg);
};
const pick = (v, path) => path.split(".").reduce((o, k) => (o == null ? o : o[k]), v);
const pointOf = async (d, part) => {
  const p = await d.step({ call: "pointOf", args: [part] });
  expect(p?.length === 2, `nothing drawn for ${part}`);
  return p;
};
// The first slider drawn, by its dataZoom index.
const slider = async (d, part) => {
  const s = json(await d.step({ call: "describe" })).sliders[0];
  expect(s, "no slider is drawn");
  return pointOf(d, `slider:${s.dataZoomIndex}:${part}`);
};
const drag = async (d, from, dx, dy = 0) => {
  await d.step({ move: from });
  await d.step({ press: from });
  // In steps, as a hand moves: quarters, which a page's coordinates hold
  // exactly, so a drag of whole pixels moves by whole pixels once the page
  // has taken its own offset off again.
  for (let k = 1; k <= 4; k++) await d.step({ move: [from[0] + (dx * k) / 4, from[1] + (dy * k) / 4] });
  await d.step({ release: [from[0] + dx, from[1] + dy] });
};
const events = async (d) => (await d.step({ events: true })) ?? [];
const lastEvent = async (d) => (await events(d)).at(-1) ?? null;

// Given steps return what to open; the others act on the open demo.
const steps = [
  [/^the demo "(\w+)"(?: in the (light|dark) palette)?( with less motion)?$/, (m) => ({ open: m[1], dark: m[2] ? m[2] === 'dark' : undefined, reduced: !!m[3] })],
  [/^a chart( in the dark palette)?( with less motion)? of:$/, (m, st) => ({ open: sceneOf(st.doc), dark: !!m[1], reduced: !!m[2] })],
  [/^(\d+) milliseconds? pass(?:es)?$/, (m, st, d) => d.step({ advance: Number(m[1]) })],
  [/^(\d+) seconds? pass(?:es)?$/, (m, st, d) => d.step({ advance: 1000 * Number(m[1]) })],
  [/^the pointer rests on item (\d+) of series (\d+)$/, async (m, st, d) => d.step({ move: await pointOf(d, `item:${m[2]}:${m[1]}`) })],
  [/^the pointer moves to (-?[\d.]+), (-?[\d.]+)$/, (m, st, d) => d.step({ move: [Number(m[1]), Number(m[2])] })],
  [/^the pointer leaves the chart$/, (m, st, d) => d.step({ leave: true })],
  [/^item (\d+) of series (\d+) is clicked$/, async (m, st, d) => {
    const p = await pointOf(d, `item:${m[2]}:${m[1]}`);
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the legend item "(.+)" is clicked$/, async (m, st, d) => {
    const p = await pointOf(d, `legend:${m[1]}`);
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the legend's (next|previous) page arrow is clicked$/, async (m, st, d) => {
    const p = await pointOf(d, `legendPage:${m[1] === "next" ? "next" : "prev"}`);
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the breadcrumb item "(.+)" of series (\d+) is clicked$/, async (m, st, d) => {
    const p = await pointOf(d, `breadcrumb:${m[2]}:${m[1]}`);
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the slider's (start|end) handle is dragged by (-?\d+) pixels$/, async (m, st, d) => drag(d, await slider(d, m[1]), Number(m[2]))],
  [/^the slider's window is dragged by (-?\d+) pixels$/, async (m, st, d) => drag(d, await slider(d, "filler"), Number(m[1]))],
  [/^the colour map's (low handle|high handle|range) is dragged by (-?\d+), (-?\d+) pixels$/, async (m, st, d) =>
    drag(d, await pointOf(d, `visualMap:0:${m[1].split(" ")[0]}`), Number(m[2]), Number(m[3]))],
  [/^the colour map's piece (\d+) is clicked$/, async (m, st, d) => {
    const p = await pointOf(d, `visualMap:0:piece:${m[1]}`);
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the grid is dragged by (-?\d+) pixels$/, async (m, st, d) => drag(d, await pointOf(d, "grid:0"), Number(m[1]))],
  [/^the wheel turns (\d+) notch(?:es)? (away from|towards) the person over the grid$/, async (m, st, d) => {
    const p = await pointOf(d, "grid:0");
    await d.step({ move: p });
    await d.step({ wheel: [...p, (m[2] === "towards" ? -1 : 1) * Number(m[1])] });
  }],
  [/^the point (-?[\d.]+), (-?[\d.]+) is clicked$/, async (m, st, d) => {
    const p = [Number(m[1]), Number(m[2])];
    await d.step({ move: p });
    await d.step({ press: p });
    await d.step({ release: p });
  }],
  [/^the point (-?[\d.]+), (-?[\d.]+) is dragged by (-?\d+), (-?\d+) pixels$/, async (m, st, d) =>
    drag(d, [Number(m[1]), Number(m[2])], Number(m[3]), Number(m[4]))],
  [/^the wheel turns (\d+) notch(?:es)? (away from|towards) the person at (-?[\d.]+), (-?[\d.]+)$/, async (m, st, d) => {
    const p = [Number(m[3]), Number(m[4])];
    await d.step({ move: p });
    await d.step({ wheel: [...p, (m[2] === "towards" ? -1 : 1) * Number(m[1])] });
  }],
  [/^the method "(\w+)" of the chart is called(?: with (.+))?$/, (m, st, d) => d.step({ call: m[1], args: m[2] ? json(`[${m[2]}]`) : [] })],
  [/^the demo's "([\w.]+)" becomes (.+)$/, (m, st, d) => d.step({ write: m[1], value: json(m[2]) })],
  [/^the (\w+) key is pressed(?: (\d+) times)?$/, async (m, st, d) => {
    for (let k = 0; k < Number(m[2] ?? 1); k++) await d.step({ key: m[1] });
  }],
  [/^a screen reader is told of a graphic "(.+)" that is:$/, async (m, st, d) => {
    const v = await d.step({ spoken: true });
    // AccessKit's word natively, ARIA's in Chromium.
    const graphic = /^(img|image)$/.test(v?.role);
    const want = st.doc.replace(/\s+/g, " ");
    expect(graphic && v.name === m[1] && v.description === want, `it is told ${JSON.stringify(v)}`);
  }],
  [/^a screen reader is told that the chart has the focus$/, async (m, st, d) => {
    const v = await d.step({ spoken: true });
    expect(v?.focus === true, `it is told ${JSON.stringify(v)}`);
  }],
  // The log starts at the chart's first frame, or where this set it aside.
  [/^what was logged so far is set aside$/, (m, st, d) => d.step({ logged: true })],
  [/^nothing is logged$/, async (m, st, d) => {
    const v = await d.step({ logged: true });
    expect(v.length === 0, `the log has ${JSON.stringify(v)}`);
  }],
  [/^the log has (a|\d+) warnings? with "(.+)"$/, async (m, st, d) => {
    const v = await d.step({ logged: true });
    const n = v.filter((l) => l.includes(m[2])).length;
    expect(m[1] === "a" ? n > 0 : n === Number(m[1]), `the log has ${JSON.stringify(v)}`);
  }],
  [/^the tooltip reads:$/, async (m, st, d) => {
    const t = await d.step({ call: "tooltipText" });
    expect(t === st.doc, `the tooltip reads ${JSON.stringify(t)}`);
  }],
  [/^no tooltip shows$/, async (m, st, d) => {
    const t = await d.step({ call: "tooltipText" });
    expect(t === "", `the tooltip reads ${JSON.stringify(t)}`);
  }],
  [/^the last event is "(\w+)"(?: of "(.+)")?$/, async (m, st, d) => {
    const v = await lastEvent(d);
    expect(v?.type === m[1] && (m[2] == null || v.name === m[2]), `the last event is ${JSON.stringify(v) ?? "none"}`);
  }],
  [/^the last event has "(\w+)" (.+)$/, async (m, st, d) => {
    const v = await lastEvent(d);
    expect(v && close(v[m[1]], json(m[2])), `the last event is ${JSON.stringify(v)}`);
  }],
  // The last event of one kind, when others (a hover, say) may follow it.
  [/^the last "(\w+)" event has "(\w+)" (.+)$/, async (m, st, d) => {
    const v = (await events(d)).filter((e) => e.type === m[1]).at(-1);
    expect(v && close(v[m[2]], json(m[3])), `the last ${m[1]} event is ${JSON.stringify(v) ?? "none"}`);
  }],
  [/^the events told are:$/, async (m, st, d) => {
    // The table's heading names the roles it compares; "name" falls back to
    // the series' name, as the events of a whole series carry no item name.
    const roles = st.table[0];
    const role = (e, r) => (r === "name" ? e.name || e.seriesName : e[r]) ?? "";
    const told = (await events(d)).map((e) => roles.map((r) => role(e, r)));
    const want = st.table.slice(1);
    expect(close(told, want), `the events told are ${JSON.stringify(told)}`);
  }],
  [/^no event is told$/, async (m, st, d) => {
    const told = await events(d);
    expect(told.length === 0, `told ${JSON.stringify(told)}`);
  }],
  [/^the method "(\w+)" of the chart(?: with (.+))? answers (.+)$/, async (m, st, d) => {
    const got = await d.step({ call: m[1], args: m[2] ? json(`[${m[2]}]`) : [] });
    const v = typeof got === "string" && /^[[{"\dn-]/.test(got) ? json(got) : got;
    expect(close(v, json(m[3])), `it answers ${JSON.stringify(got)}`);
  }],
  [/^the property "(\w+)" of the chart is "(.*)"$/, async (m, st, d) => {
    const v = await d.step({ read: `chart.${m[1]}` });
    expect(String(v) === m[2], `it is ${JSON.stringify(v)}`);
  }],
  [/^the chart describes "([\w.]+)" as (.+)$/, async (m, st, d) => {
    const v = pick(json(await d.step({ call: "describe" })), m[1]);
    expect(close(v, json(m[2])), `${m[1]} is ${JSON.stringify(v)}`);
  }],
  [/^every label of axis "(\w+)" lies between ([xy]) (-?[\d.]+) and (-?[\d.]+)$/, async (m, st, d) => {
    const axis = json(await d.step({ call: "describe" })).axes.find((a) => a.axis === m[1]);
    expect(axis?.labels?.length > 0, `axis ${m[1]} draws no labels`);
    const [lo, hi] = [Number(m[3]), Number(m[4])];
    // Boxes are rounded to a tenth of a pixel.
    const out = axis.labels.filter((l) => {
      const [a, b] = m[2] === "x" ? [l.x, l.x + l.width] : [l.y, l.y + l.height];
      return a < lo - 0.1 || b > hi + 0.1;
    });
    expect(out.length === 0, `outside: ${JSON.stringify(out)}`);
  }],
  [/^the labels of axis "(\w+)" read (\[.*\])$/, async (m, st, d) => {
    const axis = json(await d.step({ call: "describe" })).axes.find((a) => a.axis === m[1]);
    const texts = (axis?.labels ?? []).map((l) => l.text);
    expect(JSON.stringify(texts) === JSON.stringify(json(m[2])), `they read ${JSON.stringify(texts)}`);
  }],
  [/^the chart shows (\d+) items?(?: of series (\d+))?$/, async (m, st, d) => {
    const items = json(await d.step({ call: "describe" })).items.filter((i) => m[2] == null || i.seriesIndex === Number(m[2]));
    expect(items.length === Number(m[1]), `it shows ${items.length}`);
  }],
];

async function run(scenario, platform, env) {
  let d = null;
  try {
    for (const st of scenario.steps) {
      const found = steps.find(([re]) => re.test(st.text));
      if (!found) throw new Error(`line ${st.line}: no step reads "${st.text}"`);
      const m = found[0].exec(st.text);
      let g;
      try {
        g = await found[1](m, st, d);
      } catch (e) {
        throw new Error(`line ${st.line} "${st.text}": ${e.message}`);
      }
      // A step that names a demo or an option starts the chart afresh, even after a Background's.
      if (g?.open) {
        if (d) await d.close();
        const settings = {};
        if (g.dark != null) settings.dark = g.dark;
        if (g.reduced) settings.reducedMotion = true;
        d = platform === "native" ? await Native.open(g.open, settings) : await Web.open(g.open, settings, env);
      } else if (!d) {
        throw new Error(`line ${st.line}: a scenario starts with its demo`);
      }
    }
  } finally {
    if (d) await d.close();
  }
}

// ---------------------------------------------------------------- scenes

// A scenario's own chart, its elements in a doc string, is a demo of its
// own: a file beside the others, so the desktop loads it and Vite builds it
// like them. They are made before Vite starts and removed at the end.
const made = new Map();
const sceneOf = (doc) => {
  const name = `Scenario_${createHash("sha1").update(doc).digest("hex").slice(0, 10)}`;
  if (!made.has(name)) throw new Error(`the scene for this chart was not made: ${name}`);
  return name;
};
const makeScenes = (scenarios) => {
  for (const s of scenarios) {
    for (const st of s.steps) {
      if (!/^a chart.* of:$/.test(st.text) || st.doc == null) continue;
      const name = `Scenario_${createHash("sha1").update(st.doc).digest("hex").slice(0, 10)}`;
      if (made.has(name)) continue;
      const body = st.doc.split("\n").map((l) => (l ? `    ${l}` : l)).join("\n");
      const file = join(qmlDir, `${name}.qml`);
      writeFileSync(file, `// Made by features/run.mjs from ${relative(root, s.file)}:${st.line}.\nimport QtQuick\nimport Ljos.Charts\n\nDemo {\n${body}\n}\n`);
      made.set(name, file);
    }
  }
};
const removeScenes = () => {
  for (const file of made.values()) rmSync(file, { force: true });
};

// ---------------------------------------------------------------- main

const argv = process.argv.slice(2);
let platform = "both";
let only = null;
const files = [];
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === "--platform") platform = argv[++i];
  else if (argv[i] === "-n") only = argv[++i];
  else files.push(resolve(argv[i]));
}
const walk = (dir) =>
  readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? walk(p) : p.endsWith(".feature") ? [p] : [];
  });
const featureFiles = (files.length ? files : [join(root, "features")]).flatMap((f) => (statSync(f).isDirectory() ? walk(f).sort() : [f]));
const scenarios = featureFiles.flatMap(parse).filter((s) => !only || s.name.includes(only));
const platforms = platform === "both" ? ["native", "web"] : [platform];
makeScenes(scenarios);
process.on("exit", removeScenes);

const env = {};
let server = null;
if (platforms.includes("web")) {
  const need = createRequire(join(root, "web/package.json"));
  const { chromium } = need("@playwright/test");
  env.browser = await chromium.launch();
  if (process.env.CHARTS_WEB_URL) {
    env.url = process.env.CHARTS_WEB_URL;
  } else {
    const { createServer } = await import(need.resolve("vite"));
    server = await createServer({ root: join(root, "web"), configFile: join(root, "web/vite.config.js"), server: { port: 0, host: "127.0.0.1" }, logLevel: "error" });
    await server.listen();
    env.url = server.resolvedUrls.local[0].replace(/\/$/, "");
  }
}

let passed = 0;
const failed = [];
for (const s of scenarios) {
  for (const p of platforms) {
    if (s.tags.includes(`@${p === "native" ? "web" : "native"}-only`)) continue;
    const where = `${relative(root, s.file)}:${s.line}`;
    try {
      await run(s, p, env);
      passed++;
      console.log(`ok   ${p.padEnd(6)} ${where} ${s.name}`);
    } catch (e) {
      failed.push({ s, p, e });
      console.log(`FAIL ${p.padEnd(6)} ${where} ${s.name}\n       ${e.message}`);
    }
  }
}
await env.browser?.close();
await server?.close();
console.log(`\n${passed} passed, ${failed.length} failed`);
process.exit(failed.length ? 1 : 0);
