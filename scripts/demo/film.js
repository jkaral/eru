// Films eru's window with the demo notes and the made-up term from seed-history.js and seed-lessons.js. Every frame is stepped, so it is smooth on any computer.
// Usage: node scripts/demo/film.js <address of a running `eru ui`> <output folder> [width height]
// Then turn the frames into videos with compose.js.
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
const [url, out, w, h] = process.argv.slice(2);
const FPS = 24, W = +w || 1200, H = +h || 900;

(async () => {
  fs.rmSync(path.join(out, 'frames'), { recursive: true, force: true });
  fs.mkdirSync(path.join(out, 'frames'), { recursive: true });
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: W, height: H } });
  page.on('pageerror', (e) => console.log('page error:', e.message));
  let n = 0, x = W * 0.8, y = H * 0.9;
  const scenes = [];
  const pointer = () => page.evaluate(([x, y]) => {
    let c = document.getElementById('film-pointer');
    if (!c) {
      c = Object.assign(document.createElement('div'), { id: 'film-pointer', popover: 'manual', innerHTML: '<svg width="26" height="30" viewBox="0 0 26 30"><path d="M3 2v21l5.500-5 3.800 8.500 4-1.800-3.800-8.300H20z" fill="#0a0b10" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>' });
      c.style.cssText = 'position:fixed;inset:auto;margin:0;padding:0;border:0;background:none;pointer-events:none;overflow:visible';
      document.body.append(c);
    }
    c.style.left = x - 3 + 'px'; c.style.top = y - 2 + 'px';
    c.hidePopover(); c.showPopover(); // stay above dialogs
  }, [x, y]);
  const frame = async () => {
    await pointer();
    await page.evaluate((ms) => document.getAnimations().forEach((a) => { a.pause(); const end = a.effect.getComputedTiming().endTime; a.currentTime = Math.min((a.currentTime ?? 0) + ms, end); if (a.currentTime >= end) a.finish(); }), 1000 / FPS);
    await page.screenshot({ type: 'jpeg', quality: 90, path: path.join(out, 'frames', String(n++).padStart(4, '0') + '.jpg') });
  };
  const hold = async (s) => { for (let i = 0; i < s * FPS; i++) await frame(); };
  const move = async (tx, ty, s = 0.7) => {
    const [sx, sy] = [x, y], k = Math.round(s * FPS);
    for (let i = 1; i <= k; i++) { const t = i / k, e = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2; x = sx + (tx - sx) * e; y = sy + (ty - sy) * e; await page.mouse.move(x, y); await frame(); }
  };
  const to = async (sel, s) => { const b = await page.locator(sel).first().boundingBox(); await move(b.x + b.width / 2, b.y + b.height / 2, s); };
  const click = async (sel, s) => { await to(sel, s); await page.mouse.down(); await page.mouse.up(); await page.waitForTimeout(150); };
  const scroll = async (sel, gap, s) => { // until that part is this far below the top
    const [from, to] = await page.evaluate(([sel, gap]) => [scrollY, Math.min(document.documentElement.scrollHeight - innerHeight, document.querySelector(sel).getBoundingClientRect().top + scrollY - gap)], [sel, gap]);
    for (let i = 1, k = Math.round(s * FPS); i <= k; i++) { const t = i / k, e = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2; await page.evaluate((y) => scrollTo(0, y), from + (to - from) * e); await frame(); }
  };
  const scene = (caption) => scenes.push({ caption, from: n });

  await page.goto(url);
  await page.waitForSelector('#graph .plot');
  await page.selectOption('#range', '120'); // the made-up history covers one term
  await page.waitForTimeout(400);
  await page.evaluate(() => document.activeElement.blur());

  scene('See what you studied, and when');
  await hold(1);
  const g = await page.locator('#graph .plot').boundingBox();
  await move(g.x + g.width * 0.8, g.y + g.height * 0.9, 0.8);
  await move(g.x + g.width * 0.956, g.y + g.height * 0.86, 1.6);
  await hold(0.5);

  scene('Search your own handwriting');
  await click('#q', 0.8);
  for (const c of 'priority queue') { await page.keyboard.type(c); await hold(0.07); }
  await page.waitForSelector('#search .hit');
  await page.waitForTimeout(400);
  await hold(1);

  scene('Get back the page you wrote');
  await click('#search .hit .thumb', 0.8);
  await page.waitForFunction(() => document.querySelector('#photo img').complete);
  await hold(2.4);
  await page.keyboard.press('Escape');
  await page.evaluate(() => document.activeElement.blur());

  scene('Know what to look at next');
  await click('nav [data-view=review]', 0.8);
  await page.waitForSelector('#review .garden .bed');
  await hold(0.5);
  await to('#review .garden .bed', 0.7);
  await hold(1);
  await scroll('#review .step2', 90, 1);
  await hold(1.2);
  await scroll('body', 0, 0.6);

  scene('See how AI agents use your notes');
  await click('nav [data-view=agents]', 0.7);
  await page.waitForSelector('#agents .chart');
  await hold(0.8);
  await to('#agents .stairs', 0.9);
  await hold(2.4);

  await browser.close();
  fs.writeFileSync(path.join(out, 'scenes.json'), JSON.stringify({ fps: FPS, width: W, height: H, frames: n, scenes }, null, 1));
  console.log(n, 'frames,', (n / FPS).toFixed(1), 'seconds');
})().catch((e) => { console.error(e.message); process.exit(1); });
