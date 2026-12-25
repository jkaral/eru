// The Review picture on the website. Usage: node scripts/demo/shot.js <address of a running `eru ui`> <output.png>
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 1440, height: 1140 }, deviceScaleFactor: 4 / 3 });
  await p.goto(process.argv[2]); await p.click('nav [data-view=review]'); await p.waitForSelector('#review .garden .bed'); await p.mouse.move(0, 0); await p.waitForTimeout(900);
  await p.screenshot({ path: process.argv[3] }); await b.close();
})().catch((e) => { console.error(e.message); process.exit(1); });
