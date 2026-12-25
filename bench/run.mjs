// Ljós native, ljos-web, and ECharts' canvas and SVG renderers on the same
// workloads, on the same machine, interleaved: every round runs every case
// once on each, in an order that rotates from round to round, so that a
// change in the machine's load falls on all of them alike. The load average
// is noted before each run.
//
// usage: node bench/run.mjs [--rounds R] [--only lines,scatter,append] [--impl native,ljos-web,…] [--out file.json]
//
// Needs: the `bench` binary (cargo build --release -p ljos_charts --features bench
// --bin bench), the web dev server at CHARTS_WEB_URL (mise run web:dev),
// and ljos-ui's off-screen sandbox (LJOS_UI_DIR, default ../ljos-ui) for the
// native window. Writes bench/results.json (or --out); bench/summary.mjs turns it into
// the table of bench/RESULTS.md.
import { spawn } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "../web/node_modules/@playwright/test/index.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : fallback;
};
const rounds = Number(opt("rounds", 3));
const only = opt("only", "lines,scatter,append").split(",");
const impls = opt("impl", "native,ljos-web,echarts-canvas,echarts-svg").split(",");
const web = process.env.CHARTS_WEB_URL ?? "http://127.0.0.1:4391";
// `ljos-web-before`: the page of another tree's `mise run web:dev`.
const webBefore = process.env.BENCH_BEFORE_URL;
const target = process.env.CARGO_TARGET_DIR ?? resolve(here, "../target");
// Release, as an application would ship; BENCH_PROFILE=debug for a quick look.
const benchBin = resolve(target, process.env.BENCH_PROFILE ?? "release", "bench");
// `native-before`: another build and its scenes, to set a change against
// the one before it in the same rounds (BENCH_BEFORE_BIN, BENCH_BEFORE_QML).
const natives = {
  native: { bin: benchBin, qml: resolve(here, "qml") },
  "native-before": { bin: process.env.BENCH_BEFORE_BIN, qml: process.env.BENCH_BEFORE_QML },
};
const ljosUi = resolve(process.env.LJOS_UI_DIR ?? resolve(here, "../../ljos-ui"));
const duration = Number(opt("duration", 3000));
const timeoutMs = Number(opt("timeout", 90000));
// Where the runs go; bench/summary.mjs reads results.json.
const out = opt("out", "results.json");

// The suite's sizes, a few of each.
const cases = [
  { test: "lines", m: 100, n: 100 },
  { test: "lines", m: 500, n: 500 },
  { test: "lines", m: 1000, n: 1000 },
  { test: "scatter", n: 1000 },
  { test: "scatter", n: 10000 },
  { test: "scatter", n: 100000 },
  { test: "append", n: 1000, inc: 100 },
  { test: "append", n: 10000, inc: 1000 },
  { test: "append", n: 100000, inc: 10000 },
].filter((c) => only.includes(c.test));

const label = (c) =>
  c.test === "lines" ? `lines ${c.m}×${c.n}` : c.test === "scatter" ? `scatter ${c.n}` : `append ${c.n}+${c.inc}`;

const load = () => readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).map(Number);

/** Resident memory of a process and everything under it, in kB. */
function treeRss(pid) {
  const children = new Map();
  for (const entry of readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    try {
      const stat = readFileSync(`/proc/${entry}/stat`, "utf8");
      const ppid = Number(stat.slice(stat.lastIndexOf(")") + 2).split(" ")[1]);
      if (!children.has(ppid)) children.set(ppid, []);
      children.get(ppid).push(Number(entry));
    } catch {}
  }
  let total = 0;
  const walk = (p) => {
    try {
      const m = /VmRSS:\s+(\d+)/.exec(readFileSync(`/proc/${p}/status`, "utf8"));
      if (m) total += Number(m[1]);
    } catch {}
    for (const c of children.get(p) ?? []) walk(c);
  };
  walk(pid);
  return total;
}

/** The pid of the running bench binary, which the sandbox starts for us. */
function benchPid(benchBin) {
  for (const entry of readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    try {
      const cmd = readFileSync(`/proc/${entry}/cmdline`, "utf8").split("\0");
      if (cmd[0] === benchBin) return Number(entry);
    } catch {}
  }
  return null;
}

function stats(frames) {
  if (frames.length === 0) return { fps: 0, frames: 0 };
  const sorted = [...frames].sort((a, b) => a - b);
  const q = (p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
  const sum = frames.reduce((a, b) => a + b, 0);
  const mean = sum / frames.length;
  const sd = Math.sqrt(frames.reduce((a, b) => a + (b - mean) ** 2, 0) / frames.length);
  return { fps: (frames.length * 1000) / sum, frames: frames.length, mean, p50: q(0.5), p95: q(0.95), p99: q(0.99), max: sorted.at(-1), sd };
}

async function runNative(c, { bin, qml }) {
  if (!bin || !qml) return { error: "no build: set BENCH_BEFORE_BIN and BENCH_BEFORE_QML" };
  const settings = Object.entries({ ...c, duration }).map(([k, v]) => `${k}=${v}`);
  const started = Date.now();
  const child = spawn(
    "bash",
    // The app's own start is told apart from the sandbox's: the web's first
    // paint counts from navigation, so the native one counts from exec.
    [
      resolve(ljosUi, "scripts/cua-sandbox.sh"),
      "exec",
      "bash",
      "-c",
      'echo "BENCH-EXEC {\\"at\\":$(date +%s%3N)}"; exec "$@"',
      "bench",
      bin,
      qml,
      "Bench.qml",
      "800",
      "600",
      ...settings,
    ],
    { cwd: ljosUi, env: { ...process.env, LJOS_CUA_HOME: process.env.LJOS_CUA_HOME ?? resolve(target, "cua") }, stdio: ["ignore", "pipe", "pipe"] },
  );
  let out = "";
  child.stdout.on("data", (d) => (out += d));
  child.stderr.on("data", (d) => (out += d));
  let peak = 0;
  const sampler = setInterval(() => {
    const pid = benchPid(bin);
    if (pid) peak = Math.max(peak, treeRss(pid));
  }, 100);
  const timer = setTimeout(() => child.kill("SIGTERM"), timeoutMs);
  const code = await new Promise((done) => child.on("close", done));
  clearInterval(sampler);
  clearTimeout(timer);
  const line = (tag) => {
    const l = out.split("\n").find((l) => l.includes(`${tag} {`));
    return l ? JSON.parse(l.slice(l.indexOf(`${tag} {`) + tag.length + 1)) : null;
  };
  const result = line("BENCH");
  const first = line("BENCH-FIRST");
  const ready = line("BENCH-READY");
  const exec = line("BENCH-EXEC");
  // Paths relative to the checkout, which would otherwise name where it is.
  const tail = out.split("\n").filter(Boolean).slice(-5).join(" | ").replaceAll(`file://${resolve(here, "..")}/`, "");
  if (!result) return { error: `exit ${code}: ${tail}` };
  return {
    ...stats(result.frames),
    points: result.points,
    firstPaintMs: first ? first.at - (exec?.at ?? started) : null,
    sandboxMs: exec ? exec.at - started : null,
    setUpMs: ready?.setUpMs ?? null,
    rssMB: peak / 1024,
  };
}

async function runWeb(c, lib, url) {
  if (!url) return { error: "no page: set BENCH_BEFORE_URL" };
  // A server, so that its process (and the renderer and GPU processes under
  // it) can be measured.
  const server = await chromium.launchServer();
  const pid = server.process()?.pid;
  const browser = await chromium.connect(server.wsEndpoint());
  let peak = 0;
  const sampler = setInterval(() => {
    if (pid) peak = Math.max(peak, treeRss(pid));
  }, 100);
  try {
    const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    const problems = [];
    page.on("pageerror", (e) => problems.push(e.message));
    const q = new URLSearchParams({ lib, ...Object.fromEntries(Object.entries(c).map(([k, v]) => [k, String(v)])), duration: String(duration) });
    // A page that is not there is this run's result, and not the end of all.
    const measured = async () => {
      await page.goto(`${url}/bench.html?${q}`);
      return page.waitForFunction(() => window.result, null, { timeout: timeoutMs, polling: 250 });
    };
    const handle = await measured().catch((e) => {
      problems.push(String(e).split("\n")[0]);
      return null;
    });
    if (!handle) return { error: problems.join(" | ") };
    const r = await handle.jsonValue();
    return { ...stats(r.frames), points: r.points, firstPaintMs: r.firstFrameMs, setUpMs: r.setUpMs, rssMB: peak / 1024, heapMB: r.heap ? r.heap / 2 ** 20 : null };
  } finally {
    clearInterval(sampler);
    await browser.close();
    await server.close();
  }
}

const runs = [];
const machine = {
  cpu: (/model name\s*:\s*(.*)/.exec(readFileSync("/proc/cpuinfo", "utf8")) ?? [])[1],
  cores: readFileSync("/proc/cpuinfo", "utf8").match(/^processor/gm).length,
  memGB: Number(/MemTotal:\s+(\d+)/.exec(readFileSync("/proc/meminfo", "utf8"))[1]) / 2 ** 20,
  kernel: readFileSync("/proc/sys/kernel/osrelease", "utf8").trim(),
  // The build only: the path would name the person running it.
  chromium: (/(chromium[-_]\w+)/.exec(chromium.executablePath()) ?? [])[1],
};
for (let round = 0; round < rounds; round++) {
  for (const [ci, c] of cases.entries()) {
    const order = impls.map((_, i) => impls[(i + round + ci) % impls.length]);
    for (const impl of order) {
      const loadBefore = load();
      const r = natives[impl] ? await runNative(c, natives[impl]) : await runWeb(c, impl.startsWith("ljos-web") ? "ljos" : impl, impl === "ljos-web-before" ? webBefore : web);
      const run = { round, case: label(c), impl, loadBefore, ...r };
      runs.push(run);
      console.log(JSON.stringify(run, (k, v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v)));
      writeFileSync(resolve(here, out), JSON.stringify({ machine, duration, rounds, runs }, null, 1));
    }
  }
}
