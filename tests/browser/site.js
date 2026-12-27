// Opens every page of the website on a computer and on a phone, and follows its links.
// Usage: node tests/browser/site.js
const http = require('http'), fs = require('fs'), path = require('path');
const { start, open, fits, problem, report } = require('./watch');

const root = path.resolve(__dirname, '../../site');
const TYPES = { html: 'text/html', js: 'text/javascript', css: 'text/css', svg: 'image/svg+xml', webp: 'image/webp', png: 'image/png', mp4: 'video/mp4', woff2: 'font/woff2' };
// Where GitHub Pages puts a file: under /eru/, and 404.html for every address that doesn't exist.
function find(address) {
  const name = decodeURIComponent(address.split(/[?#]/)[0]);
  if (!name.startsWith('/eru/')) return;
  const file = path.join(root, name.slice(5) || 'index.html');
  return file.startsWith(root + path.sep) && fs.existsSync(file) && fs.statSync(file).isFile() ? file : undefined;
}
const server = http.createServer((req, res) => {
  const file = find(req.url), shown = file || path.join(root, '404.html');
  res.writeHead(file ? 200 : 404, { 'Content-Type': TYPES[path.extname(shown).slice(1)] || 'text/plain' });
  fs.createReadStream(shown).pipe(res);
});

const PAGES = { ...Object.fromEntries(fs.readdirSync(root).filter((f) => f.endsWith('.html') && f !== '404.html').map((f) => [f, f === 'index.html' ? '' : f])), '404.html': 'no/such/page' };
const SCREENS = {
  computer: { viewport: { width: 1280, height: 800 } },
  phone: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, reducedMotion: 'reduce' },
};

(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const home = `http://127.0.0.1:${server.address().port}`, browser = await start(), links = new Map();
  try {
    await Promise.all(Object.entries(PAGES).flatMap(([file, address]) => Object.entries(SCREENS).map(async ([screen, options]) => {
      const name = `${file} on a ${screen}`, page = await open(browser, home, name, options);
      await page.goto(`${home}/eru/${address}`);
      // Pictures further down load when they come near.
      await page.evaluate(async () => {
        for (let y = 0; y < document.body.scrollHeight; y += innerHeight) { scrollTo(0, y); await new Promise((r) => setTimeout(r, 60)); }
      });
      await page.waitForLoadState('networkidle');
      await fits(page, name);
      // The tiles behind the page answer the cursor, except for people who turn motion off, and stay off the title.
      await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
      await page.waitForTimeout(300);
      const tiles = () => page.evaluate(() => { const c = document.querySelector('#tiles canvas'), r = c.getBoundingClientRect(), t = document.createRange(); t.selectNodeContents(document.querySelector('h1')); const q = t.getClientRects()[0], all = c.getContext('2d'), sum = (d) => d.reduce((a, v) => (a * 31 + v) | 0, 7);
        return { all: sum(all.getImageData(0, 0, c.width, c.height).data), title: all.getImageData((q.left - r.left) / 4, (q.top - r.top) / 4, q.width / 4, q.height / 4).data.some(Boolean) }; });
      const { height, width } = options.viewport, before = await tiles();
      await page.mouse.move(width * .02, height * .3); await page.mouse.move(width * .1, height * .9, { steps: 5 }); await page.waitForTimeout(300);
      const after = await tiles();
      if (!options.reducedMotion && before.all === after.all) problem(`${name}: the tiles don't answer the cursor`);
      if (options.reducedMotion && before.all !== after.all) problem(`${name}: the tiles move although motion is turned off`);
      if (before.title || after.title) problem(`${name}: the tiles run through the title`);
      for (const src of await page.evaluate(() => [...document.images].filter((i) => i.complete && !i.naturalWidth).map((i) => i.src))) problem(`${name}: the picture ${src} doesn't show`);
      for (const link of await page.evaluate(() => [...document.querySelectorAll('a[href]:not([href^="#"])')].map((a) => a.href))) links.set(link, file);
      for (const id of await page.evaluate(() => [...document.querySelectorAll('a[href^="#"]')].map((a) => a.hash.slice(1)).filter((id) => id && !document.getElementById(id)))) problem(`${name}: the link #${id} goes nowhere`);
    })));
  } finally {
    await browser.close();
    server.close();
  }

  const release = fs.readFileSync(path.resolve(root, '../.github/workflows/release.yml'), 'utf8');
  let downloads = 0;
  for (const [link, file] of links) {
    const url = new URL(link.replace('https://jkaral.github.io', home));
    if (url.origin === home) {
      const to = find(url.pathname);
      if (!to) problem(`${file}: the link ${url.pathname} goes nowhere`);
      else if (url.hash && to.endsWith('.html') && !fs.readFileSync(to, 'utf8').includes(`id="${url.hash.slice(1)}"`)) problem(`${file}: the link ${url.pathname}${url.hash} goes nowhere`);
    }
    // The buttons work only for files that a release makes, by exactly that name.
    const wanted = link.match(/\/releases\/latest\/download\/(.+)$/)?.[1];
    if (wanted && ++downloads && !release.includes(`name: ${wanted}\n`)) problem(`${file}: offers ${wanted}, but release.yml doesn't make it`);
  }
  if (!downloads) problem('index.html: no download buttons found');
  report('The website works');
})().catch((e) => { problem(e.message); report('The website works'); });
