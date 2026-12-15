#!/usr/bin/env node
/**
 * Render the static UI concept to PNG with Edge (no bundler needed).
 * Usage: node scripts/ui-shot.mjs [--width 1600] [--height 1000] [--out design/ui-concept.png]
 */
import { chromium } from "../../auralis/node_modules/playwright-core/index.mjs";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const arg = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};

const width = Number(arg("width", 1600));
const height = Number(arg("height", 1000));
const out = path.resolve(root, arg("out", "design/ui-concept.png"));

const candidates = [
  process.env.EDGE_PATH,
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
].filter(Boolean);
const edge = candidates.find((p) => existsSync(p));
if (!edge) throw new Error("Microsoft Edge not found. Set EDGE_PATH.");

const browser = await chromium.launch({ executablePath: edge, headless: true });
const page = await browser.newPage({
  viewport: { width, height },
  deviceScaleFactor: 1,
  reducedMotion: "reduce",
});
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
page.on("console", (m) => {
  if (m.type() === "error") errors.push(m.text());
});

const url = pathToFileURL(path.join(root, "design/ui-concept.html")).href;
await page.goto(url, { waitUntil: "load" });
await page.evaluate(() => document.fonts.ready);
await page.waitForTimeout(250);
await page.screenshot({ path: out, animations: "disabled" });
await browser.close();

console.log(`saved ${out} (${width}x${height})`);
if (errors.length) {
  console.error("page errors:\n" + errors.join("\n"));
  process.exitCode = 1;
}
