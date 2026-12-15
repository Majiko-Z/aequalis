#!/usr/bin/env node
/** Ledger + undo end-to-end through the real Tauri window (WebView2 CDP). */
import { chromium } from "../../auralis/node_modules/playwright-core/index.mjs";

const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
const page = browser.contexts()[0].pages()[0];
await page.waitForSelector(".trow", { timeout: 15000 });

const target = process.argv[2] ?? "aequalis-svc.exe";
const row = page.locator(".trow").filter({ hasText: target }).first();
await row.click();
await page.waitForTimeout(400);
await page.locator(".seg button").filter({ hasText: /^低于正常$/ }).click();
await page.waitForTimeout(1400);

const events = await page.evaluate(async () => {
  const internals = window.__TAURI_INTERNALS__;
  return internals.invoke("ledger_recent", { limit: 10 });
});
const toast = await page.locator(".toast-title").innerText().catch(() => "");
console.log(
  JSON.stringify(
    {
      toast,
      lastEvents: events.slice(-2).map((event) => ({
        kind: event.kind,
        action: event.action,
        before: event.before,
        after: event.after,
        status: event.status,
      })),
    },
    null,
    1,
  ),
);

await page.locator(".nav-item").filter({ hasText: "事件" }).first().click();
await page.waitForTimeout(800);
await page.screenshot({ path: "design/app-events.png" });

const undoRow = page.locator(".event-row").filter({ hasText: "优先级" }).first();
await undoRow.locator(".undo").click();
await page.waitForTimeout(1400);
console.log("undo toast: " + (await page.locator(".toast-title").innerText().catch(() => "")));

const after = await page.evaluate(async () => {
  const internals = window.__TAURI_INTERNALS__;
  return internals.invoke("ledger_recent", { limit: 10 });
});
console.log(
  "last events: " +
    JSON.stringify(
      after.slice(-2).map((event) => ({
        kind: event.kind,
        status: event.status,
        before: event.before,
        after: event.after,
      })),
    ),
);
await page.screenshot({ path: "design/app-events-undone.png" });
await browser.close();
