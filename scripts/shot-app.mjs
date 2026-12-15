#!/usr/bin/env node
/**
 * Screenshot the running Vite preview of the app shell.
 * Usage: node scripts/shot-app.mjs [url] [out] [width] [height]
 */
import { chromium } from "../../auralis/node_modules/playwright-core/index.mjs";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const url = process.argv[2] ?? "http://127.0.0.1:1421/";
const out = path.resolve(root, process.argv[3] ?? "design/app-m0.png");
const width = Number(process.argv[4] ?? 1440);
const height = Number(process.argv[5] ?? 900);

const candidates = [
  process.env.EDGE_PATH,
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
].filter(Boolean);
const edge = candidates.find((candidate) => existsSync(candidate));
if (!edge) throw new Error("Microsoft Edge not found. Set EDGE_PATH.");

const browser = await chromium.launch({ executablePath: edge, headless: true });
const page = await browser.newPage({
  viewport: { width, height },
  deviceScaleFactor: 1,
  reducedMotion: "reduce",
});
const errors = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => {
  if (message.type() === "error") errors.push(message.text());
});

await page.goto(url, { waitUntil: "networkidle" });
await page.waitForSelector(".trow", { timeout: 15000 });
await page.waitForTimeout(1200);

// Select a row with real activity so the inspector is populated.
const rows = page.locator(".trow");
const count = await rows.count();
let best = 0;
let bestCpu = -1;
for (let index = 0; index < Math.min(count, 40); index += 1) {
  const text = (await rows.nth(index).innerText()).replace(/\s+/g, " ");
  const match = text.match(/(\d+[.,]\d+)%/);
  const cpu = match ? Number(match[1].replace(",", ".")) : 0;
  if (cpu > bestCpu) {
    bestCpu = cpu;
    best = index;
  }
}
if (count > 0) {
  await rows.nth(best).click();
  await page.waitForTimeout(2600);
}

await page.screenshot({ path: out, animations: "disabled" });
await browser.close();

console.log(`saved ${out} (${width}x${height}) rows=${count} selectedCpu=${bestCpu}`);
if (errors.length) {
  console.error("page errors:\n" + errors.join("\n"));
  process.exitCode = 1;
}

