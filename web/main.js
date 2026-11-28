// One demo per page: `?scene=Line`, and any root property after it
// (`&dark=true`, `&probeX=250`), as the native `picture` takes them.
// `&clock=manual` stops time until `window.clock.advance(ms)` moves it, as
// the native driver steps it: the scenarios read a frame at an exact time,
// not whenever a loaded machine got there.
import "ljos-web/runtime.css";
import { mount } from "ljos-web/object";
import { clock } from "ljos-web/QtQuick";

const scenes = import.meta.glob("../demos/qml/*.qml");
const params = new URLSearchParams(location.search);
const name = params.get("scene") ?? "Line";
const load = scenes[`../demos/qml/${name}.qml`];
if (!load) throw new Error(`no demo ${name}: ${Object.keys(scenes).join(", ")}`);
const { default: Scene } = await load();
// Before the scene exists, so its first animation starts at time 0.
if (params.get("clock") === "manual") clock.stop();
window.clock = clock;
const { object } = mount(Scene, document.getElementById("app"));

for (const [key, value] of params) {
  if (key === "scene" || key === "clock") continue;
  object[key] = value === "true" ? true : value === "false" ? false : Number.isNaN(Number(value)) ? value : Number(value);
}
if (object.probeX >= 0) object.chart.hover(object.probeX, object.probeY);

window.scene = object;
window.ready = true;
