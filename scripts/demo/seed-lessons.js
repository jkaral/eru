// Adds made-up lessons and a study plan to a running demo copy of eru, and connects AI apps to it.
// It changes the settings of the eru it talks to, so that one must run in its own home folder.
// Usage: node scripts/demo/seed-lessons.js <address of a running `eru ui`>
const url = process.argv[2];
const day = (n) => new Date(Date.now() + n * 864e5).toLocaleDateString('sv');
const graphs = 'CS 201/Graph algorithms', trees = 'CS 201/Trees';
const lessons = [
  ['CS 201', 'Breadth-first and depth-first search', graphs, 1, 2, 'learned'],
  ['CS 201', 'Dijkstra’s shortest path', graphs, 3, 3, 'learning', 2],
  ['CS 201', 'Binary search trees', trees, 1, 1, 'learned'],
  ['CS 201', 'Red-black trees', trees, 2, 2, 'learning', 5],
  ['CS 201', 'Dynamic programming', null, null, null, 'planned', 12],
  ['PHYS 101', 'Newton’s second law', 'PHYS 101/Forces', 1, 1, 'learned'],
  ['PHYS 101', 'Work and energy', 'PHYS 101/Forces', 2, 2, 'learning', 4],
  ['PHYS 101', 'Momentum', null, null, null, 'planned', 15],
];
// Areas opened at very different times, so Review shows a different plant for each.
const areas = [['CS 201', 'most'], ['PHYS 101', 'normal'], ['ENGL 104', 'normal'], ['HIST 120', 'normal'], ['ECON 101', 'light']].map(([name, emphasis]) => ({ name, emphasis }));
const post = async (path, body) => {
  const r = await fetch(url + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  if (!r.ok) throw new Error(path + ': ' + await r.text());
};
(async () => {
  const { folders } = await (await fetch(url + '/api/state')).json();
  if (!folders?.length || folders.some((f) => !(f.path || f).includes('demo'))) throw new Error('Refusing: this does not look like the demo copy of eru.');
  for (const [course, title, notebook, first_page, last_page, status, due] of lessons) {
    await post('/api/lessons/save', { course, title, notebook, first_page, last_page, status, due: due ? day(due) : undefined });
  }
  // This also answers the first-run questions, so they don't cover the pages being filmed
  await post('/api/plan', { style: 'steady', areas });
  for (const app of ['claude-desktop', 'chatgpt', 'cursor']) await post('/api/connect', { app });
  console.log(lessons.length, 'lessons and', areas.length, 'areas added');
})().catch((e) => { console.error(e.message); process.exit(1); });
