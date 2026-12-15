const { chromium } = await import("file:///F:/zhangyaohui/%E9%A1%B9%E7%9B%AE/auralis/node_modules/playwright-core/index.mjs");
const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
const page = browser.contexts()[0].pages()[0];

await page.waitForSelector(".nav-item");
await page.locator(".nav-item").filter({ hasText: "进程" }).first().click();
await page.waitForSelector(".trow", { timeout: 15000 });
await page.waitForTimeout(400);

await page.locator(".trow").filter({ hasText: "aequalis-svc.exe" }).first().click();
await page.waitForTimeout(400);
await page.locator(".seg button").filter({ hasText: /^高于正常$/ }).click();
await page.waitForTimeout(1500);
console.log("applied toast: " + (await page.locator(".toast-title").innerText().catch(() => "")));

await page.keyboard.press("Control+z");
await page.waitForTimeout(1500);
console.log("undo toast: " + (await page.locator(".toast-title").innerText().catch(() => "")));

const events = await page.evaluate(async () =>
  window.__TAURI_INTERNALS__.invoke("ledger_recent", { limit: 5 }),
);
console.log(
  JSON.stringify(
    events.slice(-2).map((event) => ({
      kind: event.kind,
      status: event.status,
      before: event.before,
      after: event.after,
    })),
  ),
);
await browser.close();
