// The benchmark workloads in a browser, timed the same way for every chart:
// `?lib=ljos` (bench/qml/Bench.qml through ljos-web), `?lib=echarts-canvas`
// or `?lib=echarts-svg`, then `test`, `n`, `m`, `inc` and `duration`.
//
// The workloads are those of the abtsoftware JavaScript chart performance
// suite, reimplemented from its parameters (its code is GPL-2.0 and is not
// copied); bench/qml/Bench.qml is the same workload for Ljós. One
// requestAnimationFrame loop calls each frame's change and times the frames;
// `window.result` holds what it measured when it is done.
const params = new URLSearchParams(location.search);
const lib = params.get("lib") ?? "ljos";
const test = params.get("test") ?? "lines";
const n = Number(params.get("n") ?? 1000);
const m = Number(params.get("m") ?? 1);
const inc = Number(params.get("inc") ?? 100);
const duration = Number(params.get("duration") ?? 3000);
const root = document.getElementById("app");

/** ECharts with the suite's workload; `step()` returns the points shown. */
async function echartsBench(renderer) {
  const echarts = await import("echarts");
  const chart = echarts.init(root, null, { renderer, useDirtyRect: renderer === "canvas" });
  const grid = { left: 50, right: 50, top: 20, bottom: 50 };
  const walk = (count, from, start) => {
    const x = [], y = [];
    let prev = from;
    for (let i = 0; i < count; i++) {
      prev += Math.random() * 10 - 5;
      x.push(start + i);
      y.push(prev);
    }
    return { x, y };
  };
  const pairs = (x, y) => x.map((v, i) => [v, y[i]]);
  let xs = [], ys = [];
  let yMin = -300, yMax = 300, delta = 0;
  if (test === "lines") {
    const series = [];
    for (let s = 0; s < m; s++) {
      const w = walk(n, 0, 0);
      series.push({
        type: "line", data: pairs(w.x, w.y), symbol: "none",
        lineStyle: { width: 2, color: `hsl(${(s * 360 / m) % 360}, 70%, 50%)` },
        large: true, largeThreshold: 100,
      });
    }
    chart.setOption({ animation: false, grid, xAxis: { type: "value", min: 0, max: n }, yAxis: { type: "value", min: -300, max: 300 }, series });
    delta = Math.max(Math.abs(yMin), Math.abs(yMax)) / 300;
  } else if (test === "scatter") {
    for (let i = 0; i < n; i++) {
      xs.push(Math.round(Math.random() * 100));
      ys.push(Math.round(Math.random() * 50));
    }
    chart.setOption({
      animation: false, grid,
      xAxis: { type: "value", min: -10, max: 110 }, yAxis: { type: "value", min: -10, max: 60 },
      series: [{ type: "scatter", data: pairs(xs, ys), symbolSize: 5, itemStyle: { color: "#00FF00" }, large: true, largeThreshold: 100 }],
    });
  } else {
    const w = walk(n, 0, 0);
    xs = w.x;
    ys = w.y;
    chart.setOption({
      animation: false, grid, xAxis: { type: "value" }, yAxis: { type: "value", scale: true },
      series: [{ type: "line", data: pairs(xs, ys), symbol: "none", large: true, largeThreshold: 100 }],
    });
  }
  return () => {
    if (test === "lines") {
      yMin -= delta;
      yMax += delta;
      chart.setOption({ yAxis: { min: yMin, max: yMax } });
      return n * m;
    }
    if (test === "scatter") {
      for (let i = 0; i < xs.length; i++) {
        xs[i] += Math.random() - 0.5;
        ys[i] += Math.random() - 0.5;
      }
      chart.setOption({ series: [{ data: pairs(xs, ys) }] });
      return xs.length;
    }
    const w = walk(inc, ys[ys.length - 1], xs.length);
    xs.push(...w.x);
    ys.push(...w.y);
    chart.setOption({ series: [{ data: pairs(xs, ys) }] });
    return xs.length;
  };
}

/** The same workload through ljos-web: Bench.qml, its frames driven from here. */
async function ljosBench() {
  await import("ljos-web/runtime.css");
  const { mount } = await import("ljos-web/object");
  const scenes = import.meta.glob("../bench/qml/Bench.qml");
  const { default: Scene } = await scenes["../bench/qml/Bench.qml"]();
  const { object } = mount(Scene, root, { test, n, m, inc, duration, selfDriven: false });
  return () => object.step();
}

const setUpStart = performance.now();
const step = lib === "ljos" ? await ljosBench() : await echartsBench(lib === "echarts-svg" ? "svg" : "canvas");
const setUpMs = performance.now() - setUpStart;
const frames = [];
// First paint counts from navigation, as the native one counts from exec:
// read when the frame after the first draw starts, so that draw was shown.
// Not the callback's own timestamp, which is the frame's start and can be
// earlier than the set-up that came before it.
let first = 0, last = 0, points = 0, painted = 0;
await new Promise((done) => {
  const frame = (now) => {
    if (first === 0) first = now;
    else {
      painted ||= performance.now();
      frames.push(now - last);
    }
    last = now;
    points = step();
    if (now - first >= duration) done();
    else requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
});
window.result = {
  frames,
  points,
  setUpMs,
  firstFrameMs: painted,
  heap: performance.memory?.usedJSHeapSize ?? null,
};
