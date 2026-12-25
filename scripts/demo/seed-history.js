// Gives the demo notes a made-up term: study sessions, chats with AI apps and confidence scores.
// Usage: node scripts/demo/seed-history.js <path to eru.db>   Only use it on a demo database.
// Run it while no eru is using that database, then seed-lessons.js once eru is running.
const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync(process.argv[2]);
const pages = db.prepare('SELECT id, notebook, source_path FROM pages ORDER BY notebook, page').all();
if (!pages.length || pages.some((p) => !p.source_path.includes('demo'))) throw new Error('Refusing: this does not look like the demo notes.');
let seed = 7;
const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);
const names = [...new Set(pages.map((p) => p.notebook))];
// Days since each notebook was last opened. Review shows another plant for each stretch of time.
const last = { 'CS 201/Graph algorithms': 0, 'CS 201/Trees': 0, 'CS 201/Sorting': 1, 'BIO 110/Cell respiration': 1, 'PHYS 101/Forces': 4 };
// These were opened on only a few days, so eru's schedule brings them back.
const few = { 'ENGL 104/Hamlet essay': [8, 10, 11], 'HIST 120/World War One': [17, 19], 'ECON 101/Supply and demand': [33, 36, 40, 41] };
const add = db.prepare('INSERT INTO events (page_id, at) VALUES (?, ?)');
db.exec('BEGIN; DELETE FROM events');
const now = Date.now(), DAY = 864e5;
for (let d = 110; d >= 0; d--) {
  const busy = (d % 7 === 3 ? 0.25 : 0.95) * (d < 16 ? 1.2 : 0.55 + 0.4 * Math.sin(d / 9) ** 2);
  for (const name of names) {
    if (few[name] ? !few[name].includes(d) : d < last[name] || (d !== last[name] && rnd() > busy * 0.4)) continue;
    const mine = pages.filter((p) => p.notebook === name);
    const midnight = new Date(now - d * DAY); midnight.setHours(0, 0, 0, 0);
    let t = d ? midnight.getTime() + (15 + rnd() * 6.5) * 36e5 : now - (1 + names.indexOf(name) * 0.8) * 36e5;
    const end = t + (22 + rnd() * 55) * 6e4;
    for (; t < end; t += (6 + rnd() * 12) * 6e4) add.run(mine[Math.floor(rnd() * mine.length)].id, new Date(Math.min(t, now)).toISOString().replace('Z', '+00:00'));
  }
}
db.exec(`UPDATE pages SET last_changed = COALESCE((SELECT MAX(at) FROM events WHERE page_id = pages.id), last_changed), first_seen = COALESCE((SELECT MIN(at) FROM events WHERE page_id = pages.id), first_seen);
UPDATE pages SET revisions = 1 + (id * 5) % 4; DELETE FROM agent_calls; DELETE FROM recalls; DELETE FROM reviews`);

const iso = (t) => new Date(t).toISOString().replace('Z', '+00:00');
const CLAUDE = 'Claude Desktop', CHATGPT = 'ChatGPT or Codex', CURSOR = 'Cursor';
// Quizzes: days ago, app, notebook, page, topic, how sure (%), what the AI app noted.
const trees = ['CS 201/Trees', 2, 'Red-black tree rotations'], dijkstra = ['CS 201/Graph algorithms', 3, 'Why Dijkstra needs positive edges'];
const work = ['PHYS 101/Forces', 2, 'Work at an angle'], nadh = ['BIO 110/Cell respiration', 1, 'Where NADH goes'], war = ['HIST 120/World War One', 1, 'How alliances spread the war'];
const quizzes = [
  [50, CLAUDE, ...trees, 35, 'Mixed up left and right rotations'],
  [44, CURSOR, ...dijkstra, 30, 'Could not give a counterexample'],
  [40, CHATGPT, ...work, 40, 'Forgot the cosine'],
  [35, CLAUDE, ...trees, 50, 'Knows when to rotate, not which way'],
  [30, CURSOR, ...dijkstra, 55, 'Found a counterexample with a hint'],
  [26, CLAUDE, ...nadh, 45, 'Skipped the electron transport chain'],
  [22, CHATGPT, ...work, 65, 'Right idea, slipped on units'],
  [18, CLAUDE, ...trees, 70, 'One slip in case 3'],
  [15, CLAUDE, ...war, 60, 'Named the alliances, not the order'],
  [12, CURSOR, ...dijkstra, 75, 'Clear example, unsure about the proof'],
  [9, CLAUDE, ...nadh, 80, 'Traced it to the last step'],
  [7, CHATGPT, ...war, 75, 'Good timeline, one date missing'],
  [5, CHATGPT, ...work, 85, 'Solved two new problems alone'],
  [3, CLAUDE, ...trees, 85, 'Explained both cases without notes'],
  [1, CLAUDE, ...dijkstra, 90, 'Gave a counterexample at once'],
];
const looks = [
  ['search_notes', 'binary search tree balance'], ['read_notes', 'CS 201/Graph algorithms, page 1'], ['search_notes', 'topological sort'], ['get_study_overview', ''],
  ['read_notes', 'PHYS 101/Forces, page 1'], ['search_notes', 'supply and demand equilibrium'], ['get_weak_spots', ''], ['read_notes', 'ENGL 104/Hamlet essay'], ['search_notes', 'merge sort or quicksort'], ['get_lessons', ''],
];
const calls = [], call = (t, app, tool, detail) => calls.push({ t, app, tool, detail });
const atHour = (d, h) => { const t = new Date(now - d * DAY); t.setHours(0, 0, 0, 0); return t.getTime() + h * 36e5; };
const recall = db.prepare('INSERT INTO recalls (at, app, notebook, page, topic, confidence, note) VALUES (?, ?, ?, ?, ?, ?, ?)');
for (const [d, app, notebook, page, topic, sure, note] of quizzes) {
  const t = atHour(d, 16 + rnd() * 3);
  call(t, app, 'get_weak_spots', ''); call(t + 6e4, app, 'read_notes', `${notebook}, page ${page}`); call(t + 9 * 6e4, app, 'save_confidence', `${topic}, ${sure}%`);
  recall.run(iso(t + 9 * 6e4), app, notebook, page, topic, sure, note);
}
// Other chats: more of them each week, oldest week first.
[1, 1, 2, 3, 3, 5, 5, 7].forEach((chats, week) => {
  for (let i = 0; i < chats; i++) {
    const d = (7 - week) * 7 + 1 + Math.floor(rnd() * 6), r = rnd(), app = r < 0.45 ? CLAUDE : r < 0.75 ? CHATGPT : CURSOR;
    let t = atHour(d, 9 + rnd() * 6);
    for (let k = 1 + Math.floor(rnd() * 3); k > 0; k--, t += (1 + rnd() * 5) * 6e4) call(t, app, ...looks[Math.floor(rnd() * looks.length)]);
  }
});
// Today
call(now - 95 * 6e4, CURSOR, 'read_notes', 'CS 201/Graph algorithms, page 3'); call(now - 94 * 6e4, CURSOR, 'search_notes', 'dijkstra closest node');
call(now - 24 * 6e4, CLAUDE, 'get_study_overview', ''); call(now - 22 * 6e4, CLAUDE, 'search_notes', 'priority queue');
calls.sort((a, b) => a.t - b.t);
const note = db.prepare('INSERT INTO agent_calls (at, app, tool, detail) VALUES (?, ?, ?, ?)');
for (const c of calls) note.run(iso(c.t), c.app, c.tool, c.detail);
db.exec('COMMIT');
console.log(db.prepare('SELECT COUNT(*) n FROM events').get().n, 'edits,', calls.length, 'look-ups and', quizzes.length, 'confidence scores added');
