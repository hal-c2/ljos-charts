// Pictures of the demos in Chromium, as the native `picture` takes them.
//
// usage: node shot.mjs <base url> <out dir> <Scene[?name=value&…]>…
// Prints one JSON line per scene: its file and what the page complained of.
import { chromium } from "@playwright/test";

const [base, out, ...scenes] = process.argv.slice(2);
const settle = Number(process.env.SETTLE_MS ?? 1500);
const browser = await chromium.launch();
try {
  for (const scene of scenes) {
    const [name, query = ""] = scene.split("?");
    const page = await browser.newPage({
      viewport: { width: 640, height: 400 },
      colorScheme: /dark=true/.test(query) ? "dark" : "light",
      reducedMotion: /reducedMotion=true/.test(query) ? "reduce" : "no-preference",
    });
    const problems = [];
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => {
      if (m.type() === "error" || m.type() === "warning") problems.push(m.text());
    });
    await page.goto(`${base}/?scene=${name}${query ? `&${query}` : ""}`);
    await page.waitForFunction(() => window.ready, null, { timeout: 30000 }).catch((e) => problems.push(String(e)));
    await page.waitForTimeout(settle);
    const file = `${out}/${name}${query ? `-${query.replace(/[=&]/g, "_")}` : ""}.web.png`;
    await page.locator("#app").screenshot({ path: file });
    console.log(JSON.stringify({ scene, file, problems }));
    await page.close();
  }
} finally {
  await browser.close();
}
