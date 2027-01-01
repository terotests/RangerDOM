#!/usr/bin/env node
// SPDX-License-Identifier: MIT
//
// Does the playground's meter (playground/web/meter.js) measure the
// browser's work? Each step is run in Chromium twice, in pages of their
// own: timed by watchPage, and not timed but counted by Chromium itself
// (the DevTools protocol's TaskDuration: every task of the main thread).
//
//   node bench/check-meter.mjs [--site=playground/dist] [--only=a,b] [--runs=3]
//
// Fails when a case's sum differs by more than 40 % and 5 ms: Chromium's
// own count has the protocol's calls (about 1 ms a step) and varies from
// run to run.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const opts = { site: path.join(ROOT, "playground", "dist"), only: "dom-mutate,simple-game,motion,layout-flexgrid,jsfb-react", runs: "3" };
for (const a of process.argv.slice(2)) {
  const m = a.match(/^--(site|only|runs)=(.*)$/);
  if (!m) throw new Error("unknown argument " + a);
  opts[m[1]] = m[2];
}
const { chromium } = createRequire(import.meta.url)("playwright");
const SITE = path.resolve(opts.site);
const HOST = `<!doctype html><iframe id="f" style="width:1200px;height:800px;border:0"></iframe><script type="module">
import { watchPage, frameMade } from "./meter.js";
const f = document.getElementById("f");
let watch = null;
window.__watchPage = (w) => { watch = watchPage(w); };
window.open_ = async (name, timed) => {
  if (!timed) window.__watchPage = null;
  await new Promise((ok) => { f.onload = ok; f.src = "cases/" + name + "/index.html"; });
  f.contentWindow.__bench.probes = false;
  await f.contentWindow.__bench.start();
  await frameMade(f.contentWindow);
  return f.contentWindow.__benchCase.steps.map((s) => s.name);
};
window.step = async (k) => {
  const w = f.contentWindow;
  if (watch) watch.start();
  await w.__bench.run(k);
  await frameMade(w);
  return watch ? watch.stop() : 0;
};
window.ready = true;
</script>`;
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const server = http.createServer((req, res) => {
  const p = path.join(SITE, decodeURIComponent(new URL(req.url, "http://x").pathname));
  const host = req.url === "/check-meter.html";
  if (!host && (!p.startsWith(SITE) || !fs.existsSync(p) || fs.statSync(p).isDirectory())) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { "content-type": host ? "text/html" : types[path.extname(p)] || "application/octet-stream", "cross-origin-opener-policy": "same-origin", "cross-origin-embedder-policy": "require-corp" });
  res.end(host ? HOST : fs.readFileSync(p));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const browser = await chromium.launch();

async function run(name, timed) {
  const page = await browser.newPage({ viewport: { width: 1300, height: 900 } });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Performance.enable");
  const busy = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "TaskDuration").value * 1000;
  await page.goto(`http://127.0.0.1:${server.address().port}/check-meter.html`);
  await page.waitForFunction(() => window.ready);
  const names = await page.evaluate(([n, t]) => window.open_(n, t), [name, timed]);
  const out = [];
  for (let k = 0; k < names.length; k++) {
    await page.waitForTimeout(100);
    const a = await busy();
    const ms = await page.evaluate((i) => window.step(i), k);
    out.push({ name: names[k], ms: timed ? ms : (await busy()) - a });
  }
  await page.close();
  return out;
}
const median = (a) => a.sort((x, y) => x - y)[a.length >> 1];
const f = (v) => v.toFixed(1).padStart(8);
let bad = 0;
for (const name of opts.only.split(",")) {
  const meter = [], chrome = [];
  for (let i = 0; i < Number(opts.runs); i++) { meter.push(await run(name, true)); chrome.push(await run(name, false)); }
  let sm = 0, sc = 0;
  for (let k = 0; k < meter[0].length; k++) {
    const m = median(meter.map((r) => r[k].ms)), c = median(chrome.map((r) => r[k].ms));
    sm += m; sc += c;
    console.log(`${name.padEnd(16)} ${meter[0][k].name.slice(0, 32).padEnd(33)} meter ${f(m)}  Chromium ${f(c)}`);
  }
  const off = Math.abs(sm - sc) > 5 && Math.abs(sm / sc - 1) > 0.4;
  if (off) bad++;
  console.log(`${name.padEnd(16)} ${"all".padEnd(33)} meter ${f(sm)}  Chromium ${f(sc)}  ${off ? "FAIL" : "ok"}`);
}
await browser.close();
server.close();
process.exit(bad ? 1 : 0);
