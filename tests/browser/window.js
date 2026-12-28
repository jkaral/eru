// Opens eru's window in a real browser: the first run, then every screen with made-up notes.
// Usage: node tests/browser/window.js <the eru program>
const { spawn } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
const { start, open, fits, problem, report } = require('./watch');

const eru = path.resolve(process.argv[2]);
const SCREENS = ['dash', 'review', 'agents', 'setup'];
const running = [], folders = [];

// Start eru with its own settings and notes. Never touches the ones of whoever runs this.
async function run(notes, plan) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'eru-window-'));
  folders.push(dir);
  for (const [name, text] of Object.entries(notes)) {
    fs.mkdirSync(path.join(dir, 'notes', path.dirname(name)), { recursive: true });
    fs.writeFileSync(path.join(dir, 'notes', name), text);
  }
  fs.mkdirSync(path.join(dir, 'eru/config'), { recursive: true });
  const text = JSON.stringify; // these strings read the same in TOML
  fs.writeFileSync(path.join(dir, 'eru/config/config.toml'), `folders = [${Object.keys(notes).length ? text(path.join(dir, 'notes')) : ''}]
data_dir = ${text(path.join(dir, 'eru/data'))}
[plan]
onboarded = ${plan}
[reader]
backend = "none"
`);
  const child = spawn(eru, ['ui', '--no-open'], { env: { ...process.env, ERU_HOME: path.join(dir, 'eru'), HOME: dir }, stdio: ['ignore', 'pipe', 'ignore'] });
  running.push(child);
  return new Promise((done, fail) => {
    child.stdout.once('data', (d) => done(String(d).match(/http:\/\/[\d.:]+/)[0]));
    child.once('error', fail);
    child.once('exit', (code) => fail(new Error(`eru stopped with code ${code}`)));
  });
}

const drawn = (page, view) => page.waitForFunction((v) => document.querySelector('#' + v)?.innerText.trim().length > 20, view);

async function firstRun(browser) {
  const home = await run({}, false), page = await open(browser, home, 'first run', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  const title = () => page.locator('#welcome h1').innerText();
  await page.locator('#welcome h1').waitFor();
  const first = await title();
  await page.locator('#wskip').click();
  await page.locator('#welcome').waitFor({ state: 'hidden' });
  await drawn(page, 'setup');
  // Skipping counts as an answer, so the questions don't come back.
  await page.reload();
  await drawn(page, 'setup');
  if (await page.locator('#welcome').isVisible()) problem(`first run: “${first}” came back after skipping it`);
}

async function everyScreen(browser) {
  const home = await run({
    'BIO 110/Cells.md': '# Cells\n\nMitochondria make most of the ATP.\n\nWhere does NADH go ??\n',
    'CS 201/Trees.md': '# Trees\n\nRed-black trees stay balanced.\n',
    // Notes are shown as text. If they ever ran as part of the page, this would ask for a file that isn't there.
    'CS 201/Web.md': '# Pages\n\nPictures use <img src="/injected" onerror="throw Error(1)"> in HTML.\n',
  }, true);
  const page = await open(browser, home, 'window', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 3);
  await page.reload();
  // The logo moves, but not for people who ask their computer for less motion.
  await page.locator('nav [data-view=dash]').click();
  const look = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => done(document.querySelector('.logo').toDataURL()))));
  const before = await look();
  await page.waitForFunction((b) => document.querySelector('.logo').toDataURL() !== b, before).catch(() => problem('the logo stands still'));
  const bare = await page.evaluate(() => [...document.querySelectorAll('#dash .blocks')].filter((c) => !c.getContext('2d').getImageData(c.width >> 1, c.height >> 1, 1, 1).data[3]).length);
  if (bare) problem(`${bare} notebooks have no picture`);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.waitForFunction(() => document.querySelector('.logo').tagName === 'svg').catch(() => problem('the logo still moves although motion is turned off'));
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  for (const width of [1440, 1200, 1050, 700, 390]) {
    await page.setViewportSize({ width, height: 800 });
    for (const view of ['dash', 'review']) {
      await page.locator(`nav [data-view=${view}]`).click();
      await drawn(page, view);
      const hit = await page.evaluate((v) => {
        const boxes = (s) => [...document.querySelectorAll(`#${v} ${s}`)].map((e) => e.getBoundingClientRect()).filter((r) => r.width);
        return boxes('.garden .say h2, .garden .say p, .garden .say .btn').some((a) => boxes('.garden .cover').some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom));
      }, view);
      if (hit) problem(`${view} screen at ${width}: a notebook covers the words`);
    }
  }
  for (const width of [1200, 700]) {
    await page.setViewportSize({ width, height: 800 });
    for (const view of SCREENS) {
      await page.locator(`nav [data-view=${view}]`).click();
      await page.locator('#' + view).waitFor();
      await drawn(page, view);
      await fits(page, `${view} screen at ${width}`);
    }
  }
  for (const [words, expected] of [['mitochondria', 'most of the ATP'], ['pictures', '<img src="/injected"'], ['zebra', 'Nothing matched']]) {
    await page.locator('#q').fill(words);
    await page.waitForFunction((t) => document.querySelector('#search').innerText.includes(t), expected).catch(() => problem(`search for “${words}” didn't show “${expected}”`));
  }
}

(async () => {
  const browser = await start();
  try {
    await Promise.all([firstRun(browser), everyScreen(browser)]);
  } finally {
    await browser.close();
    for (const child of running) { child.removeAllListeners('exit'); child.kill(); }
    await Promise.all(running.map((c) => c.exitCode ?? c.signalCode ?? new Promise((r) => c.once('exit', r))));
    for (const dir of folders) fs.rmSync(dir, { recursive: true, force: true });
  }
  report("eru's window works");
})().catch((e) => { problem(e.message); report("eru's window works"); });
