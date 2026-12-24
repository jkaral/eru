// Makes the made-up notes shown in eru's demo video and screenshots: handwritten-looking
// pages as picture-only PDFs (like a Goodnotes backup) and a few Markdown files.
// Usage: node scripts/demo/make-notes.js <output folder>   (needs Playwright with Chromium)
const { chromium } = require('playwright');
const fs = require('fs'), path = require('path');
const out = path.resolve(process.argv[2] || 'demo-notes');
const font = fs.readFileSync(path.join(__dirname, '../../site/fonts/caveat.woff2')).toString('base64');

const circle = (x, y, t) => `<circle cx="${x}" cy="${y}" r="26"/><text x="${x - 9}" y="${y + 11}">${t}</text>`;
const svg = (h, body) => `<svg viewBox="0 0 760 ${h}" height="${h}">${body}</svg>`;
const graph = svg(270, `<path d="M106 130 324 52M108 150 322 226M376 52 594 128M376 226 596 152M350 76V204"/>${circle(80, 140, 'A')}${circle(350, 44, 'B')}${circle(350, 230, 'C')}${circle(620, 140, 'D')}<g class="red"><text x="200" y="78">4</text><text x="200" y="218">1</text><text x="490" y="78">2</text><text x="490" y="218">7</text><text x="362" y="150">2</text></g>`);
const tree = svg(230, `<path d="M362 62 222 112M398 62 538 112M186 146 112 184M214 146 284 184"/>${circle(380, 44, '8')}${circle(200, 126, '3')}${circle(560, 126, '9')}${circle(96, 200, '1')}${circle(300, 200, '6')}`);
const force = svg(210, `<path d="M60 180H700M300 100h150v80H300zM450 140h150M588 130l14 10-14 10M300 140H190M202 130l-14 10 14 10"/><g class="red"><text x="610" y="136">F = 12 N</text><text x="70" y="128">friction 2 N</text></g><text x="345" y="152">5 kg</text>`);
const curve = svg(260, `<path d="M80 20V230H700M110 50C260 80 420 170 640 210M110 210C280 180 440 100 640 40"/><text x="650" y="220">demand</text><text x="650" y="40">supply</text><g class="red"><circle cx="370" cy="134" r="8"/><text x="392" y="120">equilibrium</text></g>`);

const books = {
  'CS 201/Graph algorithms': [
    ['Breadth-first search', 'uses a queue, visits level by level', 'O(V + E)', 'finds the shortest path when all edges cost the same', '* mark a node visited when you ADD it, not when you pop it'],
    ['Depth-first search', 'stack or recursion', 'good for: cycles, topological sort', 'finish times → reverse order = topological order'],
    ['Dijkstra: shortest path', 'start = 0, all the others = ∞', 'always take the closest node (priority queue)', 'if going through it is shorter, update the neighbour', graph, 'A → C → B → D = 1 + 2 + 2 = 5', '!why no negative edges ??'],
  ],
  'CS 201/Trees': [
    ['Binary search trees', 'left < node < right', tree, 'search is O(h), so balance matters', 'in-order walk gives sorted order'],
    ['Red-black trees', '1. root is black', '2. a red node has black children', '3. every path down has the same number of black nodes', '!case 3 rotation, which way ??'],
  ],
  'PHYS 101/Forces': [
    ['Newton’s second law', 'F = ma, so a = F / m', force, 'net force = 12 - 2 = 10 N', 'a = 10 / 5 = 2 m/s²'],
    ['Work and energy', 'W = F d cos θ', 'only the part along the motion counts', 'W = ΔKE', '!units: N·m = J'],
  ],
  'BIO 110/Cell respiration': [
    ['Cell respiration', 'glucose + O₂ → CO₂ + H₂O + ATP', '1. glycolysis (cytoplasm), 2 ATP', '2. Krebs cycle (matrix)', '3. electron transport ← most ATP!', '!where does NADH go ??'],
  ],
  'ECON 101/Supply and demand': [
    ['Supply and demand', curve, 'price above equilibrium → surplus', 'price below equilibrium → shortage'],
  ],
};
const typed = {
  'HIST 120/World War One.md': '# Causes of World War One\n\nM.A.I.N.: militarism, alliances, imperialism, nationalism.\n\nHow did the alliances turn a local conflict into a world war??\n',
  'ENGL 104/Hamlet essay.md': '# Hamlet essay plan\n\nThesis: Hamlet delays because he needs certainty, not because he lacks courage.\n\n- The play within a play is a test\n- Compare with Laertes, who acts at once\n',
  'CS 201/Sorting.md': '# Sorting\n\nMerge sort: O(n log n), stable, needs extra space.\n\nQuicksort: O(n log n) on average, O(n^2) with bad pivots.\n\nHeap sort: build a heap, then pop the largest n times.\n',
};
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
const html = ([title, ...lines]) => `<style>@font-face{font-family:C;src:url(data:font/woff2;base64,${font})}
*{margin:0;box-sizing:border-box}body{width:900px;height:1180px;padding:74px 64px;background:repeating-linear-gradient(#fffefa 0 53px,#d5dff0 53px 55px);font:39px/55px C;color:#1b2f75}
h1{font-size:54px;font-weight:700}p.r,.red{color:#c23b3b}svg{display:block;width:100%;margin:14px 0;fill:none;stroke:currentColor;stroke-width:3;stroke-linecap:round}svg text{fill:currentColor;stroke:none;font-size:34px}</style>
<h1>${esc(title)}</h1>${lines.map((l) => l.startsWith('<svg') ? l : l[0] === '!' ? `<p class="r">${esc(l.slice(1))}</p>` : `<p>${esc(l)}</p>`).join('')}`;

(async () => {
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 900, height: 1180 }, deviceScaleFactor: 1.5 });
  for (const [name, pages] of Object.entries(books)) {
    const shots = [];
    for (const p of pages) {
      await page.setContent(html(p));
      await page.evaluate(() => document.fonts.ready);
      shots.push((await page.screenshot({ type: 'jpeg', quality: 88 })).toString('base64'));
    }
    const pdf = await browser.newPage();
    await pdf.setContent(`<style>*{margin:0}img{display:block;width:900px;height:1180px;break-after:page}img:last-child{break-after:auto}</style>` + shots.map((s) => `<img src="data:image/jpeg;base64,${s}">`).join(''));
    const file = path.join(out, name + '.pdf');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    await pdf.pdf({ path: file, width: '900px', height: '1180px', printBackground: true });
    await pdf.close();
  }
  for (const [name, text] of Object.entries(typed)) {
    fs.mkdirSync(path.dirname(path.join(out, name)), { recursive: true });
    fs.writeFileSync(path.join(out, name), text);
  }
  await browser.close();
  console.log('Made notes in', out);
})();
