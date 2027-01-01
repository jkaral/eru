// Opens eru's window in a real browser: the first run, then every screen with made-up notes.
// Usage: node tests/browser/window.js <the eru program>
const { spawn } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
const { start, open, fits, problem, report } = require('./watch');

const eru = path.resolve(process.argv[2]);
const SCREENS = ['dash', 'review', 'agents', 'setup'];
const running = [], folders = [];
// How long something may take that is there at once on most computers. GitHub's are sometimes busy.
const SOON = 20000;
// How many checks run side by side.
const AT_ONCE = 5;

// Stands for GitHub's page of the latest release, so every screen is also checked with an update to install.
const github = require('http').createServer((_, answer) => answer.writeHead(302, { Location: 'https://github.com/jkaral/eru/releases/tag/v99.0.0' }).end());

let listening;

// Start eru with its own settings and notes. Never touches the ones of whoever runs this.
async function run(notes, plan, drive = '', written) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'eru-window-'));
  folders.push(dir);
  for (const [name, text] of Object.entries(notes)) {
    fs.mkdirSync(path.join(dir, 'notes', path.dirname(name)), { recursive: true });
    fs.writeFileSync(path.join(dir, 'notes', name), text);
    const at = written?.[name] ?? written;
    if (at instanceof Date) fs.utimesSync(path.join(dir, 'notes', name), at, at);
  }
  fs.mkdirSync(path.join(dir, 'eru/config'), { recursive: true });
  const text = JSON.stringify; // these strings read the same in TOML
  fs.writeFileSync(path.join(dir, 'eru/config/config.toml'), `folders = [${Object.keys(notes).length ? text(path.join(dir, 'notes')) : ''}]
data_dir = ${text(path.join(dir, 'eru/data'))}
[plan]
onboarded = ${plan}
[reader]
backend = "none"
${drive}`);
  // A sign-in that can't be read, so that nothing asks Google.
  if (drive) { fs.mkdirSync(path.join(dir, 'eru/data'), { recursive: true }); fs.writeFileSync(path.join(dir, 'eru/data/google-token.json'), '?'); }
  await (listening ??= new Promise((done) => github.listen(0, '127.0.0.1', done)));
  const latest = `http://127.0.0.1:${github.address().port}`;
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(https?|all)_proxy$/i.test(name)));
  const child = spawn(eru, ['ui', '--no-open'], { env: { ...env, ERU_LATEST: latest, ERU_HOME: path.join(dir, 'eru'), HOME: dir }, stdio: ['ignore', 'pipe', 'ignore'] });
  running.push(child);
  return new Promise((done, fail) => {
    child.stdout.once('data', (d) => done(String(d).match(/http:\/\/[\d.:]+/)[0]));
    child.once('error', fail);
    child.once('exit', (code) => fail(new Error(`eru stopped with code ${code}`)));
  });
}

const drawn = (page, view) => page.waitForFunction((v) => document.querySelector('#' + v)?.innerText.trim().length > 20, view);

// Search results and weak spots draw formulas, and leave prices alone.
async function formulas(browser) {
  const maths = await run({ 'PHY/Waves.md': 'The speed is $v = \\frac{\\lambda}{T_{period}}$, a book is $5 or $6 ??\n',
    'MATH/Angles.md': `The tangent of an angle: $$\\frac{\\sin a}{\\cos a} + ${'1 + '.repeat(12)}\\frac{2}{3}$$ and so on for every other angle there is.\n` }, true);
  const page = await open(browser, maths, 'formulas', { viewport: { width: 1200, height: 800 } });
  await page.goto(maths);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 2);
  await page.reload();
  await page.locator('#q').fill('speed');
  await page.locator('#search mfrac').waitFor({ timeout: 15000 }).catch(() => problem("search doesn't draw a formula"));
  if (!/a book is \$5 or \$6/.test(await page.locator('#search .hit p').innerText())) problem(`search shows prices as “${await page.locator('#search .hit p').innerText()}”`);
  await page.locator('#q').fill('period');
  await page.locator('#search mark mfrac').waitFor({ timeout: SOON }).catch(() => problem("search doesn't mark a formula with what was found"));
  if (await page.locator('#search mark').count() !== 1) problem('search marks more than the formula with what was found');
  // The excerpt would end, or start, in the middle of this one.
  for (const words of ['tangent', 'every']) {
    await page.locator('#q').fill(words);
    await page.locator('#search mark', { hasText: words }).waitFor({ timeout: SOON }).catch(() => {});
    if (await page.locator('#search mfrac').count() !== 2) problem(`search for “${words}” cuts a formula: “${await page.locator('#search .hit p').innerText()}”`);
  }
  // On a narrow window the long one moves sideways in its box.
  await page.setViewportSize({ width: 320, height: 800 });
  const [box, all] = await page.locator('#search .hit').first().evaluate((hit) => [hit.clientWidth, hit.scrollWidth]);
  if (all > box) problem(`a long formula is ${all - box} pixels wider than its search result`);
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.locator('nav [data-view=review]').click();
  await page.locator('#review .weak mfrac').waitFor({ timeout: SOON }).catch(() => problem("a weak spot doesn't draw a formula"));
}

// Search results read like the note, without the signs its app keeps in it.
async function results(browser) {
  const id = '0f1e2d3c4b5a69788796a5b4c3d2e1f0';
  const home = await run({ [`BIO ${id}/Cells ${id}.md`]: `# Cells\n\n<aside>\nRemember: the ==mitochondrion== makes \`ATP\`[^1] ^abc123\n\n</aside>\n\n![[cell.png]]\n- {{embed [[Kinetics]]}}\n- ((63f1a2b3-1234-4abc-9abc-0123456789ab)) as x^2 < 3\n- see [the book](https://example.org/a/long/address/of/a/book/about/cells/and/more)\n`,
    'BIO/Stages.md': '<table><tr><th>Stage</th><th>Place</th></tr><tr><td>Glycolysis</td>\n<td>Cytoplasm</td></tr></table>\n',
    'BIO/Boxes.md': '# Boxes\n\n:::tip Remember\nThe {{c1::ribosome}} builds {{c2::protein::a food}}\n:::\n\n!!! note "R&amp;D"\n    5 &lt; 6 !!! really ::: here\n' }, true);
  const page = await open(browser, home, 'results', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 3);
  await page.reload();
  await page.locator('#q').fill('mitochondrion');
  await page.locator('#search mark').waitFor({ timeout: SOON }).catch(() => problem('search finds nothing between ==signs=='));
  const [name, text] = [await page.locator('#search .hit .muted').innerText(), (await page.locator('#search .hit p').innerText()).replace(/\s+/g, ' ').trim()];
  if (name !== 'BIO/Cells, page 1') problem(`search calls a page from Notion “${name}”`);
  if (text !== '… the mitochondrion makes ATP • Kinetics • as x^2 < 3 • see the book …') problem(`search shows a note as “${text}”`);
  await page.locator('#q').fill('cytoplasm');
  await page.locator('#search mark', { hasText: 'Cytoplasm' }).waitFor({ timeout: SOON }).catch(() => problem('search finds nothing in a table'));
  const table = (await page.locator('#search .hit p').innerText()).replace(/\s+/g, ' ').trim();
  if (table !== '• Stage · Place • Glycolysis · Cytoplasm') problem(`search shows a table as “${table}”`);
  await page.locator('#q').fill('ribosome');
  await page.locator('#search mark', { hasText: 'ribosome' }).waitFor({ timeout: SOON }).catch(() => problem('search finds nothing in a word to guess'));
  const boxes = (await page.locator('#search .hit p').innerText()).replace(/\s+/g, ' ').trim();
  if (boxes !== 'Boxes Remember The ribosome builds protein R&D 5 < 6 !!! really ::: here') problem(`search shows coloured boxes as “${boxes}”`);
}

// While eru reads, the screen is drawn again every second. The question on a button has to stay for whoever reads it first.
async function removing(browser) {
  const home = await run({ 'BIO/Cells.md': '# Cells\nThe smallest unit of life.\n' }, true);
  const page = await open(browser, home, 'removing', { viewport: { width: 1200, height: 800 } });
  let asked = 0;
  await page.route('**/api/state', async (route) => {
    const response = await route.fetch(), json = await response.json();
    // A busy computer: the first click comes before the first answer, and there is always another question on its way.
    await new Promise((r) => setTimeout(r, 1000));
    json.index = { ...json.index, running: true, message: `Reading page ${++asked}` };
    await route.fulfill({ response, json });
  });
  await page.goto(home);
  await page.locator('nav [data-view=setup]').click();
  await page.evaluate(() => { setInterval(() => document.querySelector('nav [data-view=setup]').click(), 400); });
  const button = page.locator('#setup [data-folder]');
  // Straight on the button: on a slow computer it is replaced faster than a click can wait for it to stand still.
  await button.dispatchEvent('click');
  const before = asked;
  await page.waitForFunction((n) => +document.querySelector('#setup').innerText.match(/Reading page (\d+)/)?.[1] > n + 1, before, { timeout: 15000 }).catch(() => problem('removing: nothing new is shown while eru is slow to answer'));
  if (await button.innerText() !== 'Forget these notes?') problem(`removing: the button went back to “${await button.innerText()}”`);
  await button.dispatchEvent('click');
  await button.waitFor({ state: 'detached', timeout: SOON }).catch(() => problem("removing: the folder can't be removed while eru reads"));
  await page.unrouteAll({ behavior: 'ignoreErrors' });
  await page.close();
}

// A course from last year isn't the one to start with, and the bell says the same as the dashboard.
async function finished(browser) {
  const days = (n) => new Date(Date.now() - n * 864e5);
  const home = await run({ 'OLD/Rome.md': '# Rome\nBuilt on seven hills.\n', 'BIO/Cells.md': '# Cells\nThe smallest unit of life.\n', 'CHEM/Acids.md': '# Acids\nThey give protons away.\n' }, true, '',
    { 'OLD/Rome.md': days(200), 'BIO/Cells.md': days(9), 'CHEM/Acids.md': days(4) });
  const page = await open(browser, home, 'finished', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 3);
  await page.evaluate(() => fetch('/api/plan', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ style: 'steady', areas: [], settled: true }) }));
  await page.reload();
  const now = page.locator('#dash .now');
  await now.waitFor();
  const says = (await now.innerText()).replace(/\s+/g, ' ');
  if (!says.includes('Start with Cells') || !says.includes('1 more is waiting') || says.includes('Rome')) problem(`finished: the dashboard says “${says}”`);
  await page.locator('#bell').click();
  if (!(await page.locator('#pop').innerText()).includes('Start with Cells')) problem(`finished: the bell says “${await page.locator('#pop').innerText()}”`);
}

// Settings says what is wrong, and stays whole: here nothing was written for half a year.
async function withProblem(browser) {
  const home = await run({ 'BIO/Cells.md': '# Cells\nThe smallest unit of life.\n' }, true, '', new Date(Date.now() - 180 * 864e5));
  const page = await open(browser, home, 'with a problem', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).problems.length === 1);
  await page.reload();
  await page.locator('nav [data-view=setup]').click();
  await page.locator('#setup', { hasText: 'No changes to your notes' }).waitFor({ timeout: SOON }).catch(() => problem("Settings doesn't say what is wrong"));
  await page.locator('#setup #newpath').waitFor({ timeout: SOON }).catch(() => problem('Settings is empty when something is wrong'));
}

// A folder that only has the note app's own files says why no notes come out of it.
async function wrongKind(browser) {
  const home = await run({ 'BIO/Cells.goodnotes': 'x' }, true), page = await open(browser, home, 'wrong kind', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.locator('#setup', { hasText: "This backup isn't in PDF" }).waitFor({ timeout: SOON }).catch(() => problem("Settings doesn't say that Goodnotes' own files can't be read"));
}

// A folder that is added in Settings shows up there, although nobody leaves the screen or the field.
async function arriving(browser) {
  const more = fs.mkdtempSync(path.join(os.tmpdir(), 'eru-more-'));
  folders.push(more);
  fs.writeFileSync(path.join(more, 'Rome.md'), '# Rome\n\nCaesar crossed the Rubicon.\n');
  const home = await run({ 'BIO/Cells.md': '# Cells\n\nThe smallest unit of life.\n' }, true), page = await open(browser, home, 'arriving', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  const count = (n) => page.locator('#books h2', { hasText: `Notebooks ${n}` }).waitFor({ timeout: SOON });
  await page.locator('nav [data-view=setup]').click();
  await count(1).catch(() => problem("arriving: Settings doesn't show the first notebook"));
  await page.locator('#newpath').fill(more);
  await page.locator('#newpath').press('Enter');
  await count(2).catch(() => problem("arriving: Settings doesn't show what came with a new folder"));
  // What leads to one part of Settings shows that part, also when it is far down.
  await page.setViewportSize({ width: 390, height: 600 });
  await page.evaluate(() => { const b = document.createElement('button'); b.dataset.go = 'setup'; b.dataset.at = 'reading'; document.body.append(b); b.click(); b.remove(); });
  await page.waitForFunction(() => { const r = document.querySelector('#reading').getBoundingClientRect(); return r.top >= 0 && r.top < innerHeight; }, null, { timeout: SOON }).catch(() => problem('arriving: the way to the handwriting reader ends somewhere else in Settings'));
}

// Notes from Obsidian are shown the way they read, without the signs of Markdown.
async function tidied(browser) {
  const home = await run({ 'BIO/Membranes.md': '---\ntags: [bio]\ncreated: 2026-10-01\n---\n# Membranes\n\nThe **lipid bilayer** keeps ions out, see [[Osmosis|osmosis]].\n\n> [!note] Exam\n> Know the **sodium** pump ??\n',
    'CHEM/Labs.md': '# Labs\n- wear **goggles**\n- [ ] redo\n- [x] hand in\n\n| Acid | Where |\n|------|:-----:|\n| Citric | lemons |\n| Lactic | milk ?? |\n\nWhen |x| < 3 and |y|\n', 'PHY/Light.md': '# Light\n\n![A lamp and a polariser]\n' }, true);
  const page = await open(browser, home, 'tidied', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 3);
  await page.reload();
  const hit = page.locator('#search .hit p');
  for (const [words, text, mark] of [['membranes', 'Membranes The lipid bilayer keeps ions out, see osmosis. Exam Know the sodium pump ??', 'Membranes'], ['bio', 'tags: [bio] Membranes The lipid', 'bio'],
    ['lemons', 'Labs • wear goggles ☐ redo ☑ hand in • Acid · Where • Citric · lemons • Lactic · milk ??', 'lemons'], ['lactic', 'Labs', 'Lactic'], ['lamp', 'Light [A lamp and a polariser]', 'lamp']]) {
    await page.locator('#q').fill('');
    await page.locator('#q').fill(words);
    await page.locator('#search mark', { hasText: mark }).first().waitFor({ timeout: SOON }).catch(() => {});
    const seen = (await hit.innerText()).replace(/\s+/g, ' '), marks = await page.locator('#search mark').allInnerTexts();
    if (!seen.startsWith(text)) problem(`search for “${words}” shows “${seen}”`);
    if (marks.join() !== mark) problem(`search for “${words}” marks “${marks}”`);
  }
  // What web pages and other apps leave in a note, and what only looks like it.
  const script = fs.readFileSync(path.join(__dirname, '../../src/ui.html'), 'utf8');
  const tidy = new Function(`${script.slice(script.indexOf('const APP_MARKS'), script.indexOf('const words = '))}; return tidy;`)();
  for (const [typed, shown] of [['Title\n=====\nText', 'Title\nText'], ['a <!-- not for you -->b', 'a b'], ['one<br>two', 'one two'], ['~~old~~ _new_ and *newer*', 'old new and newer'], ['***\nAfter', 'After'],
    ['H~2~O, H<sub>2</sub>O and x^2^', 'H₂O, H₂O and x²'], ['<ul><li>one</li></ul>', '• one'], ['A &rarr; B', 'A → B'], ['5\\% \\* 3', '5% * 3'], ['the **found** one', 'the **found** one'],
    ['snake_case_name, a*b*c, 2 * 3 * 4', 'snake_case_name, a*b*c, 2 * 3 * 4'], ['what __init__ does', 'what __init__ does'], ['about ~30, a < b and c > d', 'about ~30, a < b and c > d']]) {
    const seen = tidy(typed);
    if (seen !== shown) problem(`“${typed}” is shown as “${seen}”`);
  }
  await page.locator('nav [data-view=review]').click();
  await page.locator('#review .weak', { hasText: 'Know the sodium pump ??' }).waitFor({ timeout: SOON }).catch(() => problem("a weak spot isn't shown the way it reads"));
  await page.locator('#review .weak', { hasText: 'Labs: Lactic · milk ??' }).waitFor({ timeout: SOON }).catch(() => problem("a weak spot in a table isn't shown the way it reads"));
}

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

// Someone without a backup pastes the path of their notes. The courses in them can be picked in the next step, and the end is the dashboard.
async function pastedFolder(browser) {
  const notes = fs.mkdtempSync(path.join(os.tmpdir(), 'eru-pasted-'));
  folders.push(notes);
  for (const course of ['Bio', 'Chem']) { fs.mkdirSync(path.join(notes, course)); fs.writeFileSync(path.join(notes, course, 'Week 1.md'), `# ${course}\n\nSomething to remember.\n`); }
  const home = await run({}, false), page = await open(browser, home, 'pasted folder', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.locator('#welcome [name=path]').fill(notes);
  await page.locator('#wpath').click();
  await page.locator('#welcome .tag.ok').waitFor();
  // The wrong folder is taken out again right there.
  await page.locator('[data-wdrop]').click();
  await page.locator('#welcome .tag.ok').waitFor({ state: 'detached', timeout: SOON }).catch(() => problem("pasted folder: a wrong one can't be taken out again"));
  await page.locator('#welcome [name=path]').fill('file://' + (path.sep === '/' ? '' : '/') + notes.replaceAll(path.sep, '/'));
  await page.locator('#wpath').click();
  await page.locator('#welcome .tag.ok').waitFor();
  const next = page.locator('#welcome .foot .btn:not(.light)');
  await next.click();
  await page.locator('#welcome [data-pick="1"]').waitFor({ timeout: SOON }).catch(() => problem('pasted folder: its courses are not offered'));
  for (let step = 1; step < 3; step++) await next.click();
  // What to do next stands at the app, not below all of them where nobody sees it.
  await page.locator('[data-won=cursor]').click();
  await page.locator('#welcome .item', { hasText: 'Connected Cursor' }).waitFor({ timeout: SOON }).catch(() => problem('pasted folder: connecting an app does not say what to do next'));
  await next.click();
  await page.locator('#dash .big', { hasText: '2 pages' }).waitFor({ timeout: SOON }).catch(() => problem('pasted folder: the questions do not end on the dashboard'));
  await page.setViewportSize({ width: 390, height: 800 });
  const ends = await page.evaluate(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector('#dash .cloth h2')); return [r.getBoundingClientRect().right, document.querySelector('#allBooks').getBoundingClientRect().left]; });
  if (ends[0] > ends[1]) problem(`pasted folder at 390: “Notebooks” goes ${Math.round(ends[0] - ends[1])} pixels under the button next to it`);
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
  // A newer version is offered, until the user doesn't want to hear about it.
  await page.locator('nav [data-view=dash]').click();
  const newer = page.locator('#newer', { hasText: 'eru 99.0.0 is out' });
  await newer.waitFor({ timeout: SOON }).catch(() => problem("the newer version isn't shown"));
  await page.locator('nav [data-view=setup]').click();
  await page.locator('[data-look]').click();
  await page.locator('#setup', { hasText: 'doesn’t look for newer versions' }).waitFor({ timeout: SOON }).catch(() => problem("looking for updates can't be turned off"));
  await page.locator('nav [data-view=dash]').click();
  if (await newer.isVisible()) problem('the newer version is still shown after turning that off');
  for (const [words, expected] of [['mitochondria', 'most of the ATP'], ['pictures', '<img src="/injected"'], ['zebra', 'Nothing matched']]) {
    await page.locator('#q').fill(words);
    await page.waitForFunction((t) => document.querySelector('#search').innerText.includes(t), expected).catch(() => problem(`search for “${words}” didn't show “${expected}”`));
  }
}

// A PDF of one page with writing on it: a few strokes, as a note app saves them.
const STROKES = '3 w 1 0 0 1 60 700 cm ' + Array.from({ length: 40 }, (_, i) => `${i * 11} ${(i * 37) % 30} m ${i * 11 + 8} ${(i * 53) % 34} l S`).join(' ');
// A slide with words that were typed, and a drawing between them.
const TYPED = 'BT /F1 24 Tf 60 700 Td (The nephron filters blood in the kidney) Tj ET 0.1 0.2 0.9 rg 60 300 300 300 re f';
const handwriting = () => pdfOf([STROKES]), slide = () => pdfOf([TYPED]);
function pdfOf(pages) {
  const kids = pages.map((_, i) => `${3 + 2 * i} 0 R`).join(' ');
  const parts = ['<< /Type /Catalog /Pages 2 0 R >>', `<< /Type /Pages /Kids [${kids}] /Count ${pages.length} >>`, ...pages.flatMap((drawn, i) => [
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Contents ${4 + 2 * i} 0 R >>`, `<< /Length ${drawn.length} >>\nstream\n${drawn}\nendstream`])];
  let pdf = '%PDF-1.5\n';
  const places = parts.map((p, i) => { const at = pdf.length; pdf += `${i + 1} 0 obj\n${p}\nendobj\n`; return at; });
  const table = pdf.length, size = parts.length + 1;
  return pdf + `xref\n0 ${size}\n0000000000 65535 f \n${places.map((n) => String(n).padStart(10, '0') + ' 00000 n \n').join('')}trailer\n<< /Size ${size} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
}

async function correcting(browser) {
  const home = await run({ 'BIO 110/Cells.pdf': handwriting() }, true);
  const page = await open(browser, home, 'correcting', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.handwritten === 1);
  await page.reload();
  const text = page.locator('#says textarea'), says = (words) => page.locator('#saysDone', { hasText: words }).waitFor({ timeout: SOON }).catch(() => problem(`correcting: it never said “${words}”`));
  const see = async () => { await page.locator('#bookRows [data-img]').click(); await text.waitFor(); };
  const shut = () => page.locator('#photo [aria-label=Close]').click();
  await page.locator('nav [data-view=setup]').click();
  await page.locator('#books summary').click();
  await see();
  await text.fill('The mitochondna[?] make ATP');
  await page.locator('#fix').click();
  await says('Saved');
  // The unsure word is selected with its mark, so that typing replaces both.
  await page.locator('#unsure').click();
  await page.keyboard.type('mitochondria');
  // What isn't saved yet is still there when the page is opened again.
  await shut();
  await see();
  if (await text.inputValue() !== 'The mitochondria make ATP') problem(`correcting: the page says “${await text.inputValue()}”`);
  await page.locator('#fix').click();
  await says('Saved');
  for (const [width, height] of [[1200, 800], [700, 800], [390, 700]]) {
    await page.setViewportSize({ width, height });
    await fits(page, `correcting at ${width}`);
    const over = await page.evaluate(() => { const d = document.querySelector('#photo'); return d.scrollWidth - d.clientWidth; });
    if (over > 1) problem(`correcting at ${width}: ${over} pixels wider than its box`);
  }
  await page.setViewportSize({ width: 1200, height: 800 });
  await shut();
  const found = async (words) => { await page.locator('#q').fill(''); await page.locator('#q').fill(words); return page.locator('#search .hit').waitFor({ timeout: SOON }).then(() => true, () => false); };
  if (!await found('mitochondria')) problem("correcting: search doesn't find the corrected word");
  await page.locator('#search [data-img]').click();
  await page.locator('#unfix').click();
  await says('This is what eru read');
  if (await text.inputValue() !== '') problem('correcting: going back to eru’s reading kept the correction');
}

// A typed page that was found opens the way it reads, at the words that were searched for.
async function opening(browser) {
  const lines = Array.from({ length: 80 }, (_, i) => `Line ${i} says something about plants.`).join('\n\n');
  const note = `---\ntags: bio\n---\n# Osmosis\n\nWater in general.\n\n${lines}\n\nThe **water** potential $\\frac{a}{b}$ falls in salt; see [[Cells|the cell]].\n\nWaterfall ??\n`;
  const home = await run({ 'BIO/Osmosis.md': note }, true), page = await open(browser, home, 'opening a note', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 1);
  await page.reload();
  const box = page.locator('#note .typed'), shut = () => page.locator('#note [aria-label=Close]').click();
  await page.locator('#q').fill('water potential');
  await page.locator('#search [data-note]').click();
  await box.locator('mark', { hasText: 'potential' }).waitFor({ timeout: SOON }).catch(() => problem('opening a note: nothing is marked'));
  const marks = (await box.locator('mark').allInnerTexts()).join();
  if (marks !== 'Water,water,potential') problem(`opening a note marks “${marks}”`);
  const seen = await box.evaluate((b) => { const m = [...b.querySelectorAll('mark')].pop().getBoundingClientRect(), r = b.getBoundingClientRect(); return m.top >= r.top && m.bottom <= r.bottom; });
  if (!seen) problem('opening a note: what was found has to be scrolled to');
  if (await box.locator('mfrac').count() !== 1 || /tags|\[\[/.test(await box.innerText())) problem('opening a note: it is not shown the way it reads');
  for (const [width, height] of [[1200, 800], [390, 700]]) {
    await page.setViewportSize({ width, height });
    await fits(page, `opening a note at ${width}`);
    const over = await page.evaluate(() => { const d = document.querySelector('#note'); return d.scrollWidth - d.clientWidth; });
    if (over > 1) problem(`opening a note at ${width}: ${over} pixels wider than its box`);
  }
  await page.setViewportSize({ width: 1200, height: 800 });
  await shut();
  await page.locator('nav [data-view=review]').click();
  await page.locator('#review [data-note]').first().click();
  await box.locator('h4', { hasText: 'Osmosis' }).waitFor({ timeout: SOON }).catch(() => problem('a weak spot in a typed note does not open'));
  if (await box.locator('mark').count()) problem('a weak spot opens with words marked that nobody searched for');
}

// A typed page of a PDF opens as it looks, with its drawings. Without the file, its text is there.
async function lookingAt(browser) {
  const home = await run({ 'BIO/Kidney.pdf': slide() }, true), page = await open(browser, home, 'looking at a slide', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 1);
  await page.reload();
  const picture = page.locator('#note img'), text = page.locator('#note .typed');
  await page.locator('#q').fill('nephron');
  await page.locator('#search [data-note]').click();
  await picture.waitFor({ timeout: SOON }).catch(() => problem('looking at a slide: there is no picture of it'));
  if (await text.isVisible()) problem('looking at a slide: its text is there next to the picture');
  for (const [width, height] of [[1200, 800], [390, 700]]) {
    await page.setViewportSize({ width, height });
    const over = await page.evaluate(() => { const d = document.querySelector('#note'); return [d.scrollWidth - d.clientWidth, d.scrollHeight - d.clientHeight]; });
    if (Math.max(...over) > 1) problem(`looking at a slide at ${width}: ${over.join(' and ')} pixels bigger than its box`);
  }
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.locator('#note [aria-label=Close]').click();
  await page.route('**/api/look*', (route) => route.fulfill({ contentType: 'image/png', body: '' }));
  await page.locator('#search [data-note]').click();
  await text.locator('mark', { hasText: 'nephron' }).waitFor({ timeout: SOON }).catch(() => problem('looking at a slide: without the file, its text is not there'));
}

// The list in Settings finds a notebook by any words of its name and folders, and says which of two with one name it is.
async function listed(browser) {
  const home = await run(Object.fromEntries(['Year 11/Biologie/Lecture 10', 'Year 12/Biologie/Lecture 2', 'Year 11/Biologie/Lecture 2', 'Year 11/Français/Révolution'].map((name) => [`${name}.md`, `What ${name} is about.`])), true);
  const page = await open(browser, home, 'list of notebooks', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 4);
  await page.reload();
  await page.locator('nav [data-view=setup]').click();
  await page.locator('#books summary').click();
  const rows = async (typed, wanted) => {
    await page.locator('#bookFilter').fill(typed);
    const shown = (await page.locator('#bookRows .item').allInnerTexts()).map((row) => row.split('\n').slice(0, 2).join(', ').split(' · ')[0]);
    if (shown.join('; ') !== wanted.join('; ')) problem(`list of notebooks: “${typed}” shows ${shown.join('; ')}`);
  };
  await rows('', ['Lecture 2, Year 11, Biologie', 'Lecture 2, Year 12, Biologie', 'Lecture 10, Biologie', 'Révolution, Français']);
  await rows('francais revol', ['Révolution, Français']);
  await rows('lecture year 12', ['Lecture 2, Year 12, Biologie']);
  await rows('chemistry', []);
}

// From the page that is open to the ones beside it, whether they are written or typed.
async function turning(browser) {
  const home = await run({ 'BIO/Kidney.pdf': pdfOf([TYPED, STROKES, TYPED]), 'BIO/Alone.md': 'One page about the liver and what it does.' }, true), page = await open(browser, home, 'turning pages', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 4);
  await page.reload();
  await page.locator('nav [data-view=setup]').click();
  await page.locator('#books summary').click();
  const at = async (dialog, title) => { await page.locator(`${dialog} .head b`, { hasText: title }).waitFor({ timeout: SOON }).catch(() => problem(`turning pages: “${title}” never opened`)); await page.locator(`${dialog} [data-turn=before]`).waitFor({ timeout: SOON }).catch(() => problem(`turning pages: ${title} has no way on`)); };
  await page.locator('#bookRows [data-note="BIO/Alone"]').click();
  await page.locator('#note .typed', { hasText: 'liver' }).waitFor({ timeout: SOON }).catch(() => problem('turning pages: a typed notebook does not open from the list'));
  if (await page.locator('#note [data-turn]:visible').count()) problem('turning pages: a note of one page has arrows');
  await page.locator('#note [aria-label=Close]').click();
  await page.locator('#bookRows [data-img]').click();
  await at('#photo', 'Kidney, page 2');
  await page.locator('#photo [data-turn=after]').click();
  await at('#note', 'Kidney, page 3');
  if (!await page.locator('#note [data-turn=after]').isDisabled()) problem('turning pages: there is a page after the last one');
  await page.keyboard.press('ArrowLeft');
  await at('#photo', 'Kidney, page 2');
  await page.keyboard.press('ArrowLeft');
  await at('#note', 'Kidney, page 1');
  if (await page.locator('dialog[open]').count() !== 1) problem('turning pages: two pages are open at once');
  await page.setViewportSize({ width: 390, height: 700 });
  await fits(page, 'turning pages at 390');
}

// All results can be seen, and a search that finds nothing or fails says so.
async function more(browser) {
  const notes = Object.fromEntries(Array.from({ length: 30 }, (_, i) => [`BIO/Plant ${i}.md`, `Chlorophyll of plant number ${i} takes in light.\n`]));
  const home = await run(notes, true), page = await open(browser, home, 'more results', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 30);
  await page.reload();
  const hits = page.locator('#search .hit'), names = () => page.locator('#search .hit .muted').allInnerTexts();
  await page.locator('#q').fill('chlorophyll');
  await page.locator('#more').waitFor({ timeout: SOON }).catch(() => problem('search: there is no way to more results'));
  const first = await names();
  for (const wanted of [24, 30]) {
    await page.locator('#more').click();
    await page.waitForFunction((n) => document.querySelectorAll('#search .hit').length === n, wanted, { timeout: SOON }).catch(() => {});
    if (await hits.count() !== wanted) problem(`search shows ${await hits.count()} results instead of ${wanted}`);
  }
  const all = await names();
  if (first.join() !== all.slice(0, first.length).join() || new Set(all).size !== 30) problem('search: looking for more changes the results that were there');
  if (await page.locator('#more').count()) problem('search offers more results when all are there');
  await page.evaluate(() => { window.fetch = () => Promise.reject(new Error('gone')); });
  await page.locator('#q').fill('light');
  await page.locator('#search [role=alert]', { hasText: 'eru isn\'t answering' }).waitFor({ timeout: SOON }).catch(() => problem('a search that fails says nothing'));
}

// Practising: the page stays covered until it is asked for, and how it went is saved.
// A typed note is practised the way it reads, with its formulas, tables and lists drawn.
async function asItReads(browser) {
  const note = '# Energy $E = mc^2$\n\nThe **mass** is ==everything==, see [[Einstein|him]]. Avogadro: 10^23.\n\n$$\\frac{1}{2} m v^2$$\n\n- kinetic\n- potential\n\n| form | unit |\n|---|---|\n| heat | J |\n\n> [!tip] Exam\n> Know the units <b onclick="throw Error(1)">well</b> <img src="/injected">\n';
  const home = await run({ 'PHY/Energy.md': note }, true), page = await open(browser, home, 'a note as it reads', { viewport: { width: 1200, height: 900 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 1);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  await page.locator('.rank [data-practise="PHY/Energy"]').click();
  await page.locator('#round h3 msup').waitFor({ timeout: SOON }).catch(() => problem('practising: a formula in a heading is not drawn'));
  await page.locator('#look').click();
  const typed = page.locator('#round .typed');
  for (const part of ['mfrac', 'td', 'li', 'strong', 'mark', 'sup', 'blockquote']) if (!await typed.locator(part).count()) problem(`practising: the note has no ${part}`);
  const seen = await typed.innerText(), signs = ['**', '==', '[[', '$', '|', '[!', '<', '\\'].filter((s) => seen.includes(s));
  if (signs.length) problem(`practising: the note still shows ${signs.join(' ')}`);
  if (await typed.locator('img, [onclick]').count()) problem('practising: HTML from a note is in the page');
  for (const width of [1200, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await fits(page, `a note as it reads at ${width}`);
  }
  if (process.env.SHOT) { await page.setViewportSize({ width: 1200, height: 900 }); await page.screenshot({ path: process.env.SHOT }); }
}

async function practising(browser) {
  const home = await run({ 'BIO 110/Cells.md': '# Cells\n\nMitochondria make most of the ATP.\n', 'BIO 110/Deck.md': '#flashcards\n\nWhat is ATP::Energy currency\n', 'BIO 110/Empty.md': '# Hm\n\n1 + 1\n', 'BIO 110/Hebrew.md': '# התא\n\nהתא הוא יחידת החיים.\nThe cell.\n', 'BIO 110/Lab 3.md': '# Titration, $1 < pH$\n\n## Results\nIt took 21.4 mL.\n\n## Colours\nPink at the end.\n', 'LAW/Lab 3.md': '# Moot court\n\nWho speaks first in court.\n' }, true);
  const page = await open(browser, home, 'practising', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 6);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  const says = (words) => page.locator('#round', { hasText: words }).waitFor({ timeout: SOON }).catch(() => problem(`practising: it never said “${words}”`));
  const begin = (name) => page.locator(`.rank [data-practise="${name}"]`).click();
  await begin('BIO 110/Empty');
  await says('Nothing to practise yet');
  await page.locator('#enough').click();
  await begin('BIO 110/Hebrew');
  await page.locator('#look').click();
  // Hebrew starts on the right, and a line in English on the left.
  const starts = await page.evaluate(() => {
    const box = document.querySelector('#round .typed'), texts = document.createTreeWalker(box, NodeFilter.SHOW_TEXT), all = box.getBoundingClientRect(), pad = parseFloat(getComputedStyle(box).paddingLeft);
    const at = (words) => { const r = document.createRange(); let text = texts.currentNode = box; do text = texts.nextNode(); while (!text.data.includes(words)); const i = text.data.indexOf(words); r.setStart(text, i); r.setEnd(text, i + words.length); return r.getBoundingClientRect(); };
    return Math.abs(at('התא הוא').right - all.right + pad) < 20 && Math.abs(at('The cell').left - all.left - pad) < 3;
  });
  if (!starts) problem('practising: Hebrew and English start on the wrong side');
  await page.locator('#practise [aria-label=Close]').click();
  await begin('BIO 110/Lab 3');
  await says('Results (Titration');
  if (await page.locator('#practiseT').innerText() !== 'Practise Lab 3 (BIO 110)') problem('two notebooks with one name look the same');
  if (!await page.locator('#round h3 .muted math').count()) problem('practising: a formula in the subject is not drawn');
  await page.locator('#practise [aria-label=Close]').click();
  await begin('BIO 110/Cells');
  await says('What do you remember');
  if ((await page.locator('#round').innerText()).includes('ATP')) problem('practising: the answer shows before it is asked for');
  await page.locator('#look').click();
  await says('most of the ATP');
  for (const width of [1200, 390]) {
    await page.setViewportSize({ width, height: 800 });
    await fits(page, `practising at ${width}`);
  }
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.locator('[data-answer=not]').click();
  await says('You knew 0 of 1');
  await page.locator('#enough').click();
  // A flashcard in a note: its own question, then its answer, and nothing to delete.
  await begin('BIO 110/Deck');
  await says('What is ATP');
  if ((await page.locator('#round').innerText()).includes('currency')) problem('practising: the back of a flashcard shows before it is asked for');
  await page.locator('#look', { hasText: 'Show the answer' }).click();
  await says('Energy currency');
  if (await page.locator('#badQ').count()) problem("practising: a flashcard in a note can't be deleted here");
  await page.locator('[data-answer=knew]').click();
  await says('You knew 1 of 1');
  await page.locator('#enough').click();
  await page.locator('.rank', { hasText: '15% sure' }).waitFor({ timeout: SOON }).catch(() => problem("practising: the review screen doesn't show how it went"));
}

// An exam date: the days before it are filled, and they can go to a calendar.
async function exam(browser) {
  const home = await run({ 'BIO 110/Cells.md': '# Cells\n\nMitochondria make most of the ATP.\n', 'CS 201/Trees.md': '# Trees\n\nRed-black trees stay balanced.\n',
    'BIO 110/BIO110_Lecture_05_enzymes_final_version_annotated_2.md': '# Enzymes\n| a | b |\n|-|-|\n| c | d |\n```python\nrate = 5\n```\n' }, true);
  const page = await open(browser, home, 'exam', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 3);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  await page.locator('#editPlan').dispatchEvent('click');
  await page.locator('.choose', { hasText: 'BIO 110' }).locator('label').first().click();
  const date = await page.evaluate(() => { const d = new Date(); d.setDate(d.getDate() + 6); return d.toLocaleDateString('sv'); });
  await page.locator('[data-exam]').fill(date);
  for (const width of [1200, 390]) {
    await page.setViewportSize({ width, height: 800 });
    await fits(page, `exam date at ${width}`);
  }
  await page.setViewportSize({ width: 1200, height: 800 });
  const next = page.locator('#welcome .foot .btn:not(.light)');
  await next.click();
  await next.click();
  await page.locator('#review', { hasText: 'BIO 110 in 6 days' }).waitFor({ timeout: SOON }).catch(() => problem("exam: the review screen doesn't show the exam"));
  // Escape leaves the questions, as Cancel does.
  await page.locator('#editPlan').dispatchEvent('click');
  await page.locator('#welcome h1').waitFor();
  await page.keyboard.press('Escape');
  await page.locator('#welcome').waitFor({ state: 'hidden', timeout: SOON }).catch(() => problem("exam: Escape doesn't close the questions"));
  // The name of a file has no spaces to break it at.
  await page.setViewportSize({ width: 390, height: 800 });
  const inside = async (what) => { if (await page.evaluate(() => [...document.querySelectorAll('.view:not([hidden]) .panel')].some((e) => e.clientWidth && e.scrollWidth > e.clientWidth))) problem(`${what} at 390: words run out of their box`); };
  await inside('the days before an exam');
  await page.locator('#q').fill('enzymes');
  await page.locator('#search mark').first().waitFor({ timeout: SOON }).catch(() => problem('exam: search finds nothing'));
  await inside('results');
  const found = (await page.locator('#search .hit p').first().innerText()).replace(/\s+/g, ' ').trim();
  if (found !== 'Enzymes • a · b • c · d rate = 5') problem(`search shows a small table and code as “${found}”`);
  await page.locator('nav [data-view=review]').click();
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.locator('#report').click();
  await page.locator('#paper[open]').waitFor();
  const report = await page.locator('#text').inputValue();
  if (!/## Exams\n\n- BIO 110: \w+ \d+, in 6 days/.test(report) || !/## Planned before the exams\n(?:\n- \w+ \d+: .+)*\n- \w+ \d+: BIO 110\/Cells\n/.test(report)) problem(`exam: the study report says “${report}”`);
  await page.keyboard.press('Escape');
  await page.locator('[data-test="BIO 110"]').click();
  await page.locator('#look').click();
  await page.locator('[data-answer=partly]').click();
  await page.locator('#round', { hasText: 'Go over these pages' }).waitFor({ timeout: SOON }).catch(() => problem('exam: the practice test has no end'));
  if (!(await page.locator('#round .item').innerText()).includes('page 1')) problem('exam: the test does not say which page to go over');
  await fits(page, 'the end of a test');
  await page.locator('#enough').click();
  const [file] = await Promise.all([page.waitForEvent('download'), page.locator('#toCal').click()]);
  const text = fs.readFileSync(await file.path(), 'utf8');
  if (!text.includes(`DTSTART;VALUE=DATE:${date.replaceAll('-', '')}`) || !text.includes('SUMMARY:Go over Cells')) problem('exam: the calendar file misses the exam or the notebook');
  // Choosing another area as well keeps the date.
  await page.locator('[data-area]', { hasText: 'CS 201' }).click();
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).plan.areas.length === 2);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  await page.locator('#review', { hasText: 'BIO 110 in 6 days' }).waitFor({ timeout: SOON }).catch(() => problem('exam: the date is gone after choosing another area'));
  // "Everything" is one click away from the areas, and must not cost the date either.
  await page.locator('[data-area=""]').click();
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).plan.areas.length === 0);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  if ((await page.locator('#review').innerText()).includes('in 6 days')) problem('exam: an area that is not studied still has its exam');
  await page.locator('[data-area]', { hasText: 'BIO 110' }).click();
  await page.locator('#review', { hasText: 'BIO 110 in 6 days' }).waitFor({ timeout: SOON }).catch(() => problem('exam: the date is gone after looking at everything'));
}

// Copilot and Muse can't connect to eru, so the report is copied and their site opens.
async function pasting(browser) {
  const notes = Object.fromEntries(Array.from({ length: 40 }, (_, i) => [`BIO 110/Lecture ${i}.md`, `# Lecture ${i}\n\n${'Why does the membrane let water through but not salt? '.repeat(5)}??\n`]));
  const home = await run(notes, true);
  const page = await open(browser, home, 'pasting', { viewport: { width: 1200, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'] });
  await page.context().route(/^https:\/\/(copilot\.microsoft\.com|muse\.ai)\/$/, (route) => route.fulfill({ contentType: 'text/html', body: '<title>AI</title>' }));
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 40);
  await page.reload();
  await page.locator('#report').click();
  await page.locator('#paper[open]').waitFor();
  const report = await page.locator('#text').inputValue(), whole = report.length;
  for (const [name, most] of [['Microsoft Copilot', 4000], ['Meta Muse', Infinity]]) {
    const [site] = await Promise.all([page.waitForEvent('popup'), page.locator('[data-site]', { hasText: name }).click()]);
    await site.close();
    await page.bringToFront();
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    if (!copied.includes('ask me first') || !copied.includes('## Weak spots')) problem(`pasting: ${name} gets only “${copied.slice(0, 80)}”`);
    if (copied.length > most) problem(`pasting: ${copied.length} characters are too many for ${name}`);
    if (most === Infinity && copied.length < whole) problem(`pasting: ${name} gets only a part of the report`);
    const shorter = (await page.locator('#pasted').innerText()).includes('shorter');
    if (shorter !== (whole > most)) problem(`pasting: ${name} ${shorter ? 'says' : "doesn't say"} that the report is shorter`);
  }
  if (whole <= 4000) problem('pasting: this report is too short to try the limit');
  for (const width of [1200, 390]) {
    await page.setViewportSize({ width, height: 800 });
    await fits(page, `the report at ${width}`);
    const over = await page.evaluate(() => { const d = document.querySelector('#paper'); return d.scrollWidth - d.clientWidth; });
    if (over > 1) problem(`the report at ${width}: ${over} pixels wider than its box`);
  }
}

// Someone signed in to Google Drive chooses the folders with their notes, also inside other folders.
async function choosing(browser) {
  const home = await run({}, true, '[drive]\nclient_id = "x"\nclient_secret = "x"\n');
  const page = await open(browser, home, 'choosing', { viewport: { width: 1200, height: 800 } });
  const inside = { '': [['school', 'School', false], ['class', 'Class <b>notes</b>', true]], school: [['bio', 'Biology', false]], bio: [['lab', 'Lab', false]], lab: [] };
  await page.route((url) => url.pathname === '/api/drive/folders', (route) => route.fulfill({ json: { folders: inside[new URL(route.request().url()).searchParams.get('in')].map(([id, name, shared]) => ({ id, name, shared })) } }));
  await page.goto(home);
  await page.locator('nav [data-view=setup]').click();
  await page.locator('#pickDrive').click();
  const list = page.locator('#driveList'), into = (name) => list.locator('.into', { hasText: name }).click();
  const chosen = async () => (await (await page.request.get(`${home}/api/state`)).json()).drive.folders.map((f) => f.name).join();
  await list.locator('.item', { hasText: 'Class <b>notes</b>' }).filter({ hasText: 'Shared with you' }).waitFor({ timeout: SOON }).catch(() => problem('choosing: a shared folder is missing'));
  await into('School');
  await list.locator('[data-drive=bio]').click();
  await list.locator('[data-drive=bio]', { hasText: 'Remove' }).waitFor();
  if (await chosen() !== 'Biology') problem(`choosing: “${await chosen()}” instead of Biology`);
  await into('Biology');
  await list.locator('.item', { hasText: 'Included' }).waitFor({ timeout: SOON }).catch(() => problem("choosing: doesn't say that a folder in a chosen one is included"));
  await into('Lab');
  await list.getByText('No folders in here.').waitFor();
  for (const width of [1200, 390]) { await page.setViewportSize({ width, height: 800 }); await fits(page, `choosing at ${width}`); }
  await page.locator('#folders .round').click();
  const remove = page.locator('#setup [data-drive=bio]');
  await remove.click();
  if (await chosen() !== 'Biology') problem('choosing: a folder is gone after one click');
  await remove.click();
  await page.locator('#setup', { hasText: 'Now choose the folders' }).waitFor({ timeout: SOON }).catch(() => problem("choosing: a folder can't be removed"));
}

// The study report leaves out what is known by now, and names a notebook once.
async function reporting(browser) {
  const days = (n) => new Date(Date.now() - n * 864e5);
  const notes = { 'OLD/Rome.md': '# Rome\nBuilt on seven hills.\n', 'BIO/2026-09-07.md': '# Osmosis\nWhy does water move??\n', 'BIO/Cells.md': '# Cells\nWhat is a ribosome??\nIt makes proteins.\n', 'BIO/Diffusion.md': 'Diffusion in a leaf\n\nreview: this step\n' };
  const home = await run(notes, true, '', { 'BIO/Diffusion.md': days(21), 'OLD/Rome.md': days(200), 'BIO/2026-09-07.md': days(20), 'BIO/Cells.md': days(20) });
  const page = await open(browser, home, 'reporting', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 4);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  await page.locator('[data-practise="BIO/Cells"]').last().dispatchEvent('click');
  await page.locator('#look').click();
  await page.locator('[data-answer=knew]').click();
  await page.locator('#enough').click();
  await page.locator('#report').click();
  await page.locator('#paper[open]').waitFor();
  const report = await page.locator('#text').inputValue();
  const under = (title) => (report.split(`\n## ${title}\n\n`)[1] || '').split('\n\n')[0].trim();
  for (const [title, wanted] of [
    ['Due for review', '- BIO/Diffusion: last opened 21 days ago\n- BIO/2026-09-07 (Osmosis): last opened 20 days ago'],
    ['Weak spots', '- BIO/2026-09-07, page 1 (marked for review): Osmosis: Why does water move??\n- BIO/Diffusion, page 1 (marked for review): Diffusion in a leaf: review: this step'],
    ['Not due, but not opened for two weeks', '- OLD/Rome: last opened 200 days ago'],
  ]) if (under(title) !== wanted) problem(`reporting: under “${title}” is “${under(title)}”`);
}

// With more courses than fit on the screen, the questions still have their white panel behind them.
async function manyCourses(browser) {
  const home = await run(Object.fromEntries(Array.from({ length: 16 }, (_, i) => [`Course ${i + 1}/Notes.md`, `# Lecture ${i + 1}\n\nSomething to remember.\n`])), true);
  const page = await open(browser, home, 'many courses', { viewport: { width: 1200, height: 800 } });
  await page.goto(home);
  await page.waitForFunction(async () => (await (await fetch('/api/state')).json()).counts.pages === 16);
  await page.reload();
  await page.locator('nav [data-view=review]').click();
  await page.locator('#editPlan').dispatchEvent('click');
  for (const width of [1200, 390]) {
    await page.setViewportSize({ width, height: 800 });
    const over = await page.evaluate(() => document.querySelector('#welcome .foot').getBoundingClientRect().bottom - document.querySelector('#welcome form').getBoundingClientRect().bottom);
    if (over > 0) problem(`many courses at ${width}: the questions go ${Math.round(over)} pixels past their panel`);
  }
}

(async () => {
  const browser = await start();
  try {
    // All at once, a small computer has no time left to draw, and buttons never stand still to be clicked.
    const left = [firstRun, pastedFolder, tidied, formulas, results, removing, finished, reporting, withProblem, wrongKind, arriving, everyScreen, correcting, practising, asItReads, opening, more, lookingAt, turning, listed, exam, choosing, manyCourses, pasting];
    const next = async () => { while (left.length) await left.shift()(browser); };
    await Promise.all(Array.from({ length: AT_ONCE }, next));
  } finally {
    await browser.close();
    for (const child of running) { child.removeAllListeners('exit'); child.kill(); }
    await Promise.all(running.map((c) => c.exitCode ?? c.signalCode ?? new Promise((r) => c.once('exit', r))));
    github.close();
    for (const dir of folders) fs.rmSync(dir, { recursive: true, force: true });
  }
  report("eru's window works");
})().catch((e) => { problem(e.message); report("eru's window works"); });
