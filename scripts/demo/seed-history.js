// Gives the demo notes a made-up term of study history, so the dashboard has something to show.
// Usage: node scripts/demo/seed-history.js <path to eru.db>   Only use it on a demo database.
const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync(process.argv[2]);
const pages = db.prepare('SELECT id, notebook, source_path FROM pages ORDER BY notebook, page').all();
if (!pages.length || pages.some((p) => !p.source_path.includes('demo'))) throw new Error('Refusing: this does not look like the demo notes.');
let seed = 7;
const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);
const names = [...new Set(pages.map((p) => p.notebook))];
// Days since each notebook was last opened, so a few are due for review.
const last = { 'CS 201/Graph algorithms': 0, 'BIO 110/Cell respiration': 1, 'CS 201/Trees': 0, 'PHYS 101/Forces': 2, 'CS 201/Sorting': 1 };
// These were opened on only a few days, so eru's schedule brings them back soon.
const few = { 'HIST 120/World War One': [4, 6], 'ENGL 104/Hamlet essay': [8, 10, 11], 'ECON 101/Supply and demand': [33, 36, 40, 41] };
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
UPDATE pages SET revisions = 1 + (id * 5) % 4; COMMIT`);
console.log(db.prepare('SELECT COUNT(*) n FROM events').get().n, 'edits added');
