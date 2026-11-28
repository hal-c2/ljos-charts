// The demos of ../demos/qml in a browser, through ljos-web: the same QML and
// the same Rust (`Chart`, built for wasm32 by `ljos-web faces`) as natively.
import { fileURLToPath } from "node:url";
import { defaultClientConditions, defineConfig } from "vite";
import qml, { kernelConditions } from "ljos-web/vite";

const path = (relative) => fileURLToPath(new URL(relative, import.meta.url));
const target = process.env.CARGO_TARGET_DIR ?? path("../target");

export default defineConfig({
  base: "./",
  plugins: [
    qml({
      qmlc: process.env.QMLC ?? `${target}/debug/qmlc`,
      // What `ljos-web faces ../crates/ljos_charts` wrote (`mise run web:faces`).
      faces: path("../crates/ljos_charts/pkg/faces"),
    }),
  ],
  resolve: {
    dedupe: ["solid-js", "@solidjs/web", "ljos-web"],
    conditions: [...kernelConditions(), ...defaultClientConditions],
  },
  server: { fs: { allow: [path("..")] } },
  build: {
    rollupOptions: {
      input: { index: path("index.html"), echarts: path("echarts.html") },
    },
  },
});
