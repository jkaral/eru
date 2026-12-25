// Takes the screenshots for eru's Microsoft Store page, with made-up notes.
// Prepare a demo copy first with scripts/demo (make-notes.js, seed-history.js, seed-lessons.js).
// Usage: node desktop/store/screenshots.js <address of a running `eru ui`> <output folder>
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
const [url, out] = process.argv.slice(2);
(async () => {
  fs.mkdirSync(out, { recursive: true });
  const b = await chromium.launch();
  // 1920 x 1080 in the file, laid out like a window of 1440 x 810 so the text stays readable.
  const p = await b.newPage({ viewport: { width: 1440, height: 810 }, deviceScaleFactor: 4 / 3 });
  const shot = async (name) => { await p.evaluate(() => document.activeElement.blur()); await p.waitForTimeout(900); await p.screenshot({ path: path.join(out, name + '.png') }); };
  await p.goto(url);
  await p.waitForSelector('#graph .plot');
  await p.selectOption('#range', '120');
  await shot('1-dashboard');
  for (const [i, view] of ['agents', 'lessons', 'progress', 'review'].entries()) {
    await p.click(`nav [data-view=${view}]`);
    await shot(`${i + 3}-${view}`);
  }
  await p.fill('#q', 'priority queue');
  const page = p.locator('#search .hit .thumb').first();
  if (await page.waitFor({ timeout: 5000 }).then(() => true, () => false)) {
    await page.click();
    await p.waitForFunction(() => document.querySelector('#photo img').complete);
    await shot('2-search');
  } else console.log('No handwritten page was found, so there is no 2-search.png. Has the handwriting reader read the notes?');
  await b.close();
})();
