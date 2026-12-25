// bench/results.json as the table of bench/RESULTS.md: per case and
// implementation, the median over rounds of each measure, and the range of
// frame rates the rounds gave.
//
// usage: node bench/summary.mjs [results.json]
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const file = process.argv[2] ?? resolve(here, "results.json");
const { machine, duration, rounds, runs } = JSON.parse(readFileSync(file, "utf8"));
const impls = ["native-before", "native", "ljos-web-before", "ljos-web", "echarts-canvas", "echarts-svg"];
const median = (xs) => {
  const s = xs.filter((x) => x != null && Number.isFinite(x)).sort((a, b) => a - b);
  if (!s.length) return null;
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};
const f = (v, d = 0) => (v == null ? "–" : v.toFixed(d));
const cases = [...new Set(runs.map((r) => r.case))];

console.log(`${machine.cpu}, ${machine.cores} threads, ${machine.memGB.toFixed(0)} GB, Linux ${machine.kernel}; ${rounds} rounds of ${duration} ms each.\n`);
console.log("| case | implementation | fps (median, range) | frame p50 / p95 / max ms | first paint ms | peak RSS MB | load (1 min) |");
console.log("|---|---|---|---|---|---|---|");
for (const c of cases) {
  for (const impl of impls) {
    const rs = runs.filter((r) => r.case === c && r.impl === impl);
    if (!rs.length) continue;
    const ok = rs.filter((r) => !r.error);
    if (!ok.length) {
      console.log(`| ${c} | ${impl} | failed: ${rs[0].error.slice(0, 80)} | | | | |`);
      continue;
    }
    const fps = ok.map((r) => r.fps);
    const lo = Math.min(...fps), hi = Math.max(...fps);
    const loads = ok.map((r) => r.loadBefore[0]);
    console.log(
      `| ${c} | ${impl} | ${f(median(fps), 1)} (${f(lo, 1)}–${f(hi, 1)}) | ${f(median(ok.map((r) => r.p50)))} / ${f(median(ok.map((r) => r.p95)))} / ${f(median(ok.map((r) => r.max)))} | ${f(median(ok.map((r) => r.firstPaintMs)))} | ${f(median(ok.map((r) => r.rssMB)))} | ${f(Math.min(...loads))}–${f(Math.max(...loads))} |`,
    );
  }
}
