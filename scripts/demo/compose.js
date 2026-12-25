// Turns filmed frames into videos (needs ffmpeg).
// Usage: node scripts/demo/compose.js <film folder> site|linkedin <output.mp4>
//   site:     the window alone, for the website
//   linkedin: 1080x1350 with captions and an end card
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs'), path = require('path');
const [dir, kind, out] = process.argv.slice(2);
const film = JSON.parse(fs.readFileSync(path.join(dir, 'scenes.json')));
const frames = path.join(dir, 'frames', '%04d.jpg');
const encode = ['-c:v', 'libx264', '-preset', 'slow', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', '-an'];
const ffmpeg = (args) => execFileSync('ffmpeg', ['-y', '-loglevel', 'error', ...args], { stdio: 'inherit' });
if (kind === 'site') { ffmpeg(['-framerate', film.fps, '-i', frames, ...encode, '-crf', '27', out]); process.exit(); }

const W = 1080, H = 1350, vw = 984, vh = Math.round(vw * film.height / film.width / 2) * 2, x = (W - vw) / 2, y = H - vh - 48, END = 3;
const site = path.resolve(__dirname, '../../site');
const art = 'data:image/webp;base64,' + fs.readFileSync(path.join(site, 'img/dusk.webp')).toString('base64');
const font = (f) => fs.readFileSync(path.join(site, 'fonts', f)).toString('base64');
const card = (body) => `<style>@font-face{font-family:B;src:url(data:font/woff2;base64,${font('besley.woff2')})}@font-face{font-family:I;src:url(data:font/woff2;base64,${font('instrument-sans.woff2')});font-weight:400 700}
*{margin:0;box-sizing:border-box}body{width:${W}px;height:${H}px;background:url(${art}) center/cover;color:#fff;font-family:I;position:relative;overflow:hidden}
h1{position:absolute;left:64px;right:64px;top:0;height:${y}px;display:flex;align-items:center;font:400 66px/1.05 B;letter-spacing:-.02em;text-wrap:balance;text-shadow:0 2px 24px #0a1a5a66}
.end{height:100%;display:flex;flex-direction:column;justify-content:center;padding:0 72px;background:#1a4bd0}.end b{font:400 104px/1 B;letter-spacing:-.03em}.end p{font-size:40px;line-height:1.35;margin-top:44px}.end i{font:600 34px I;margin-top:60px;background:#fff;color:#1a4bd0;padding:22px 34px;border-radius:99px;align-self:flex-start}</style>${body}`;
(async () => {
  const browser = await chromium.launch(), page = await browser.newPage({ viewport: { width: W, height: H } });
  const shot = async (name, html, o) => { await page.setContent(html); await page.evaluate(() => document.fonts.ready); const f = path.join(dir, name); await page.screenshot({ path: f, ...o }); return f; };
  const cards = [];
  for (const [i, s] of film.scenes.entries()) cards.push(await shot(`card${i}.png`, card(`<h1>${s.caption}</h1>`)));
  const end = await shot('end.png', card('<div class="end"><b>Your notes,<br>for any AI agent</b><p>eru is free and open source, and runs on your own computer.</p><i>jkaral.github.io/eru</i></div>'));
  const mask = await shot('mask.png', `<style>body{margin:0;background:#000}div{width:${vw}px;height:${vh}px;background:#fff;border-radius:22px}</style><div></div>`, { clip: { x: 0, y: 0, width: vw, height: vh } });
  await browser.close();
  const secs = film.scenes.map((s, i) => ((film.scenes[i + 1]?.from ?? film.frames) - s.from) / film.fps);
  const inputs = cards.flatMap((c, i) => ['-loop', '1', '-framerate', film.fps, '-t', secs[i], '-i', c]);
  const k = cards.length;
  ffmpeg([...inputs, '-framerate', film.fps, '-i', frames, '-loop', '1', '-framerate', film.fps, '-i', mask, '-loop', '1', '-framerate', film.fps, '-t', END, '-i', end, '-filter_complex',
    `${cards.map((_, i) => `[${i}:v]setsar=1[c${i}]`).join(';')};${cards.map((_, i) => `[c${i}]`).join('')}concat=n=${k}:v=1[bg];[${k}:v]scale=${vw}:${vh}:flags=lanczos,format=rgba[w];[${k + 1}:v]format=gray[m];[w][m]alphamerge=shortest=1[win];[bg][win]overlay=${x}:${y}:shortest=1,format=yuv420p,setsar=1[main];[${k + 2}:v]format=yuv420p,setsar=1[e];[main][e]concat=n=2:v=1[v]`,
    '-map', '[v]', '-r', film.fps, ...encode, '-crf', '20', out]);
})();
