#!/usr/bin/env node
/**
 * End-to-end check against the real Tauri window through WebView2 CDP.
 * Launch the app with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222.
 */
import { chromium } from "../../auralis/node_modules/playwright-core/index.mjs";

const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
const context = browser.contexts()[0];
const pages = context.pages();
if (!pages.length) throw new Error("no webview page");
const page = pages[pages.length - 1];
await page.waitForSelector(".trow", { timeout: 15000 });

const target = process.argv[2] ?? "aequalis-svc.exe";
const priority = process.argv[3] ?? "浣庝簬姝ｅ父";

const row = page.locator(".trow").filter({ hasText: target }).first();
await row.click();
await page.waitForTimeout(400);

const selected = await page.locator(".ins-title").innerText();
const current = await page.locator(".seg button.on").innerText();

await page.locator(".seg button").filter({ hasText: new RegExp("^" + priority + "$") }).first().click();
await page.waitForTimeout(1200);

let toast = "";
try {
  toast = await page.locator(".toast-title").innerText({ timeout: 1500 });
} catch {
  toast = "(no toast)";
}
const detail = await page.locator(".toast-detail").innerText().catch(() => "");
const after = await page.locator(".seg button.on").innerText();

console.log(JSON.stringify({ target, selected, current, clicked: priority, after, toast, detail }, null, 2));
await browser.close();

