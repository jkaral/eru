// Adds a made-up study plan to a running demo copy of eru, and connects AI apps to it.
// It changes the settings of the eru it talks to, so that one must run in its own home folder.
// Usage: node scripts/demo/seed-plan.js <address of a running `eru ui`>
const url = process.argv[2];
// Areas opened at very different times, so Review shows a different plant for each.
const areas = [['CS 201', 'most'], ['PHYS 101', 'normal'], ['ENGL 104', 'normal'], ['HIST 120', 'normal'], ['ECON 101', 'light']].map(([name, emphasis]) => ({ name, emphasis }));
const post = async (path, body) => {
  const r = await fetch(url + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  if (!r.ok) throw new Error(path + ': ' + await r.text());
};
(async () => {
  const { folders } = await (await fetch(url + '/api/state')).json();
  if (!folders?.length || folders.some((f) => !(f.path || f).includes('demo'))) throw new Error('Refusing: this does not look like the demo copy of eru.');
  // This also answers the first-run questions, so they don't cover the pages being filmed
  await post('/api/plan', { style: 'steady', areas });
  for (const app of ['claude-desktop', 'chatgpt', 'cursor']) await post('/api/connect', { app });
  console.log(areas.length, 'areas added');
})().catch((e) => { console.error(e.message); process.exit(1); });
