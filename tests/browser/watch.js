// Opens pages in a real browser and collects everything that goes wrong on them.
// Needs Playwright. On GitHub it uses the Chrome that is already there.
const { chromium } = require('playwright');

const problems = [];
const problem = (text) => { if (!problems.includes(text)) problems.push(text); };

const start = () => chromium.launch({ channel: process.env.CI ? 'chrome' : undefined });

// A page that may only talk to `home`. Its mistakes, missing files and requests to other places are problems.
async function open(browser, home, name, options) {
  const context = await browser.newContext(options);
  await context.route((url) => url.origin !== home, (route) => {
    problem(`${name}: asked for ${route.request().url()}, but nothing may be loaded from elsewhere`);
    return route.abort();
  });
  const page = await context.newPage();
  page.on('pageerror', (e) => problem(`${name}: ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error' && m.location().url !== page.url()) problem(`${name}: ${m.text()} (${m.location().url})`); });
  page.on('response', (r) => { if (r.status() >= 400 && !r.request().isNavigationRequest()) problem(`${name}: ${r.url()} answered ${r.status()}`); });
  return page;
}

// Can people scroll the page sideways? Something is wider than the window then.
async function fits(page, name) {
  const extra = await page.evaluate(() => {
    const hidden = [document.documentElement, document.body].some((e) => /clip|hidden/.test(getComputedStyle(e).overflowX));
    return hidden ? 0 : document.documentElement.scrollWidth - document.documentElement.clientWidth;
  });
  if (extra > 1) problem(`${name}: ${extra} pixels wider than the window`);
}

// Say what is wrong, in the log and on the pull request.
function report(what) {
  for (const p of problems) console.log(process.env.CI ? `::error title=${what}::${p.replace(/%/g, '%25').replace(/\r?\n/g, '%0A')}` : `✗ ${p}`);
  if (!problems.length) console.log(`✓ ${what}`);
  process.exitCode = problems.length ? 1 : 0;
}

module.exports = { start, open, fits, problem, report };
