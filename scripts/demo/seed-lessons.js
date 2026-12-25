// Adds made-up lessons to a running demo copy of eru.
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
(async () => {
  for (const [course, title, notebook, first_page, last_page, status, due] of lessons) {
    const r = await fetch(url + '/api/lessons/save', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ course, title, notebook, first_page, last_page, status, due: due ? day(due) : undefined }) });
    if (!r.ok) throw new Error(await r.text());
  }
  // Answer the first-run questions, so they don't cover the pages being filmed
  const r = await fetch(url + '/api/plan', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ style: 'steady', areas: [] }) });
  if (!r.ok) throw new Error(await r.text());
  console.log(lessons.length, 'lessons added');
})();
