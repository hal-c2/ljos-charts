// One demo per page: `?scene=Line`, and any root property after it
// (`&dark=true`, `&probeX=250`), as the native `picture` takes them.
import "ljos-web/runtime.css";
import { mount } from "ljos-web/object";

const scenes = import.meta.glob("../demos/qml/*.qml");
const params = new URLSearchParams(location.search);
const name = params.get("scene") ?? "Line";
const load = scenes[`../demos/qml/${name}.qml`];
if (!load) throw new Error(`no demo ${name}: ${Object.keys(scenes).join(", ")}`);
const { default: Scene } = await load();
const { object } = mount(Scene, document.getElementById("app"));

for (const [key, value] of params) {
  if (key === "scene") continue;
  object[key] = value === "true" ? true : value === "false" ? false : Number.isNaN(Number(value)) ? value : Number(value);
}
if (object.probeX >= 0) object.chart.hover(object.probeX, object.probeY);

window.scene = object;
window.ready = true;
