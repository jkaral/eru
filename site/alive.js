// The two things on the website that move by themselves: the word "eru" in the title, and the notebook that gets written and read.
// Without this file, or for people who ask for less motion, the page shows the word, the notebook and one answer, all still.
'use strict';
(() => {
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  if (still.matches) return;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms)), about = (n) => n * (.8 + Math.random() * .4);
  // Resolves while the element is on the screen, so nothing runs where nobody looks
  function watch(el, part) {
    let on = false, go = [];
    new IntersectionObserver(([e]) => { on = e.isIntersecting; if (on) { go.forEach((f) => f()); go = []; } }, { threshold: part }).observe(el);
    return () => (on ? Promise.resolve() : new Promise((r) => go.push(r)));
  }

  // ---- The word ----
  // Its pixels come from the still picture in the page. Now and then a rainbow runs through it, it waves, hops or shines;
  // it stays readable all along. Pointing at it makes it fall apart and come back together.
  function word(svg) {
    const [, , W, H] = svg.getAttribute('viewBox').split(' ').map(Number), PAD = 5, INK = getComputedStyle(svg).color;
    const bits = [...svg.querySelector('path').getAttribute('d').matchAll(/M(\d+) (\d+)h(\d+)/g)].flatMap(([, a, b, n]) => Array.from({ length: +n }, (_, i) => ({ a: +a + i, b: +b })));
    const c = document.createElement('canvas'), x = c.getContext('2d');
    c.width = W + 2 * PAD; c.height = H + 2 * PAD; c.setAttribute('aria-hidden', 'true');
    c.style.cssText = `position:absolute;left:${-PAD / W * 100}%;top:${-PAD / H * 100}%;width:${c.width / W * 100}%;height:${c.height / H * 100}%;image-rendering:pixelated`;
    const paint = (fn) => { x.clearRect(0, 0, c.width, c.height); bits.forEach((p, i) => { const [dx, dy, ink] = fn(p, i); x.fillStyle = ink || INK; x.fillRect(Math.round(PAD + p.a + dx), Math.round(PAD + p.b + dy), 1, 1); }); };
    const RAINBOW = ['#24493b', '#5f7a2e', '#f2c14e', '#fff3e6', '#c8462c', '#8a3f5c', '#2f4f6d'], letter = (p) => (p.a < 17 ? 0 : p.a < 32 ? 1 : 2);
    const ACTS = {
      *rainbow() { for (let n = 0; n < W + 4 * RAINBOW.length; n += 2) { paint((p) => [0, 0, RAINBOW[Math.floor((n - p.a - p.b / 3) / 4)]]); yield; } },
      *wave() { for (let n = 0; n < 34; n++) { const f = Math.sin(n / 33 * Math.PI) * 2.4; paint((p) => [0, Math.sin(n / 2 - p.a / 5) * f]); yield; } },
      *hop() { const up = [0, 1, -2, -4, -4, -3, 0, 1, 0]; for (let n = 0; n < 17; n++) { paint((p) => [0, up[n - letter(p) * 4] || 0]); yield; } },
      *shine() { for (let n = -4; n < W + H; n += 3) { paint((p) => { const far = Math.abs(p.a + p.b - n); return [0, 0, far < 2 ? '#fff3e6' : far < 5 && '#a8321a']; }); yield; } },
      *burst() { const to = bits.map((p) => [(p.a - W / 2) * .12 + (Math.random() - .5) * 9, (p.b - H / 2) * .4 + (Math.random() - .5) * 9]); for (let n = 0; n <= 16; n++) { const f = Math.sin(n / 16 * Math.PI); paint((p, i) => [to[i][0] * f, to[i][1] * f, i % 3 === 0 && f > .3 && RAINBOW[i % 7]]); yield; } },
    };
    paint(() => [0, 0]);
    svg.parentNode.append(c); svg.style.visibility = 'hidden';
    const seen = watch(c, 0);
    let next = 'rainbow', wake = () => {};
    c.parentNode.onpointerenter = () => { next = 'burst'; wake(); };
    (async () => {
      await wait(900);
      for (;;) {
        await seen();
        const act = next, others = ['wave', 'hop', 'shine'];
        next = act === 'rainbow' ? others[Math.floor(Math.random() * 3)] : 'rainbow';
        for (const _ of ACTS[act]()) await wait(55);
        paint(() => [0, 0]);
        await Promise.race([wait(about(1300)), new Promise((r) => { wake = r; })]);
      }
    })();
  }

  // ---- The notebook ----
  // Where things are in img/notebook.webp, on a grid of 1760 by 1100. PEN follows the handwriting in the order it was
  // written: [path, thickness of the line, seconds]. MARKS are what eru points at while it answers. New picture: new numbers.
  const PEN = [
    ['M555 128 Q700 128 890 152', 84, .5], ['M1050 188L1165 206', 56, .15], ['M530 176Q700 184 885 210', 58, .3], ['M580 214L915 244', 58, .3],
    ['M478 272Q760 290 1010 322', 60, .35], ['M462 308Q700 324 930 352', 60, .3],
    ['M412 600C400 480 560 405 750 405S1130 480 1115 625S960 790 780 775S405 700 412 590', 96, .9],
    ['M616 485L586 616', 170, .25], ['M808 485L788 590', 170, .2], ['M966 565L944 712', 180, .25], ['M750 632L734 714', 170, .2],
    ['M1155 428Q1090 470 990 508', 30, .15], ['M1080 394L1225 432', 60, .15], ['M582 606Q480 750 372 802', 34, .2], ['M255 800L470 830', 90, .25], ['M535 884Q760 930 1000 958', 104, .5],
    ['M1345 225L1690 232', 72, .3], ['M1345 276L1760 296', 52, .25], ['M1345 314L1735 324', 50, .2], ['M1650 428L1760 414', 40, .1], ['M1760 692C1620 650 1550 590 1566 500', 90, .35], ['M1566 492Q1590 450 1634 436', 40, .1],
    ['M1362 572L1512 574', 56, .15], ['M1680 492L1760 492', 56, .1], ['M1645 548L1760 556', 70, .15], ['M1322 816L1760 846', 92, .3], ['M1328 936L1760 958', 110, .4],
  ];
  const MARKS = {
    stacks: { at: [770, 600], size: 1.22, lines: [['M556 512L678 520', 34], ['M546 538L670 546', 34], ['M536 564L662 572', 34], ['M522 590L650 598', 34], ['M744 510L870 518', 34], ['M736 536L864 544', 34], ['M726 561L854 569', 34], ['M898 592L1028 600', 34], ['M892 620L1026 628', 34], ['M882 648L1018 656', 34], ['M878 676L1014 688', 34], ['M680 656L814 664', 34], ['M668 684L802 694', 34]] },
    grana: { at: [770, 760], size: 1.16, lines: [['M540 902Q760 940 995 964', 74]] },
    list: { at: [760, 330], size: 1.2, lines: [['M466 316Q700 332 928 356', 44]] },
    stroma: { at: [1500, 300], size: 1.2, lines: [['M1348 284Q1560 288 1760 300', 40]] },
    why: { at: [1500, 860], size: 1.22, lines: [['M1332 946Q1540 952 1760 964', 84]] },
  };
  const NS = 'http://www.w3.org/2000/svg';
  const make = (name, at, into) => { const e = document.createElementNS(NS, name); for (const k in at) e.setAttribute(k, at[k]); into.append(e); return e; };
  const line = ([d, width], into) => make('path', { d, 'stroke-width': width, pathLength: 1, 'stroke-dasharray': '1 2', 'stroke-dashoffset': 1 }, into);
  const pull = (p, ms, delay = 0) => p.animate([{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], { duration: ms, delay, fill: 'forwards', easing: 'cubic-bezier(.45,.1,.35,1)' });

  function notebook(book, talk) {
    const page = book.firstElementChild, svg = make('svg', { viewBox: '0 0 1760 1100', 'aria-hidden': 'true' }, page);
    const turns = [...talk.children], marker = make('g', { class: 'marker' }, svg);
    talk.classList.add('reading');
    // Each answer appears word by word; a word inside <span data-mark> also marks its place on the page
    turns.forEach((t) => {
      const words = document.createTreeWalker(t.querySelector('.it p'), NodeFilter.SHOW_TEXT), all = [];
      while (words.nextNode()) all.push(words.currentNode);
      all.forEach((n) => n.replaceWith(...n.data.split(/(\s+)/).map((w) => { if (!w.trim()) return w; const s = document.createElement('i'); s.textContent = w; return s; })));
    });
    const look = ([x, y], size) => { const go = (v) => Math.min(0, Math.max(1 - size, .5 - v * size)) * 100; page.style.transform = `translate(${go(x / 1760)}%,${go(y / 1100)}%) scale(${size})`; };
    const point = (name) => { const m = MARKS[name]; look(m.at, m.size); m.lines.forEach((l, i) => pull(line([l[0].replace(/\d+/g, (n) => +n + Math.round(Math.random() * 6 - 3)), l[1]], marker), 420 + l[1] * 6, 350 + i * 70)); };

    // The empty pages lie on top; the pen rubs them away, so the real handwriting comes out
    const blank = new Image(), seen = watch(book, .45);
    let empty;
    blank.onload = () => {
      if (book.getBoundingClientRect().top < innerHeight) return;
      const mask = make('mask', { id: 'pen', maskUnits: 'userSpaceOnUse', x: 0, y: 0, width: 1760, height: 1100 }, make('defs', {}, svg));
      make('rect', { width: 1760, height: 1100, fill: '#fff' }, mask);
      const strokes = PEN.map((p) => line(p, make('g', { fill: 'none', stroke: '#000' }, mask)));
      empty = make('image', { href: blank.src, width: 1760, height: 1100, preserveAspectRatio: 'none', mask: 'url(#pen)' }, svg);
      empty.write = async () => {
        let t = 200;
        const runs = strokes.map((s, i) => { const a = pull(s, PEN[i][2] * 640, t); t += PEN[i][2] * 540; return a; });
        await Promise.all(runs.map((a) => a.finished));
        await empty.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 250, fill: 'forwards' }).finished;
        empty.remove(); mask.remove();
      };
    };
    blank.src = 'img/notebook-blank.webp';

    (async () => {
      await seen();
      if (empty) await empty.write();
      for (let n = 0; ; n = (n + 1) % turns.length) {
        const turn = turns[n], old = [...marker.children];
        turns.forEach((t) => t.classList.toggle('on', t === turn));
        old.forEach((m) => { m.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 400, fill: 'forwards' }).finished.then(() => m.remove()); });
        look([880, 550], 1);
        await wait(1300);
        turn.classList.add('reads');
        await wait(500);
        let mark;
        for (const w of turn.querySelectorAll('.it i')) {
          const m = w.closest('[data-mark]')?.dataset.mark;
          if (m && m !== mark) { point(m); await wait(500); }
          mark = m;
          w.classList.add('on');
          await wait(about(/[.,?!”]$/.test(w.textContent) ? 190 : 75));
        }
        turn.classList.add('said');
        await wait(4600);
        await seen();
        turn.classList.add('gone');
        await wait(380);
        turn.classList.remove('on', 'reads', 'said', 'gone');
        turn.querySelectorAll('.it i').forEach((w) => w.classList.remove('on'));
      }
    })();
  }

  document.querySelectorAll('.eru svg').forEach(word);
  notebook(document.querySelector('.book'), document.querySelector('.talk'));
})();
