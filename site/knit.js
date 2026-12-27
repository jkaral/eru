// Knitting: every pixel is a stitch. The website and eru's window (ui.rs serves this file) draw their fabric with it.
// Someone draws a small picture, one pixel for each stitch, and this turns it into wool. The fabric gives way under the
// cursor and a press sends a tug through it. It only works while something moves; a still fabric costs nothing.
'use strict';
const Knit = (() => {
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const WOOL = { night: '#17131f', orange: '#ff7a1a', yellow: '#ffd83d', pink: '#ff9ccb', blue: '#2a46e8', plum: '#5a1f7a', white: '#fff4ea', sky: '#7cc4ff', green: '#12805c', red: '#e5384f' };
  const TALL = .86; // a stitch is a bit wider than it is tall

  // ---- Patterns, as rows of letters. '#' and 'o' are the two wools, a dot leaves the ground ----
  const ROWS = {
    leaf: ['......#......', '.....###.....', '.#...###...#.', '.##.#####.##.', '..#########..', '...###o###...', '##.##ooo##.##', '...###o###...', '..#########..', '.##.#####.##.', '.#...###...#.', '.....###.....', '......#......'],
    zig: ['#.....#.....', '##...###...#', '.##.##.##.##', '..###...###.', '...#.....#..'],
    dot: ['#..', '.#.'],
    book: ['...............', '.######.######.', '.#....#.#....#.', '.#.oo.#.#.oo.#.', '.#....#.#....#.', '.#.oo.#.#.oo.#.', '.#....#.#....#.', '.######.######.', '......###......', '...............'],
    fleck: ['......', '..#...', '......', '....#.'],
  };
  const dot = (c, x, y, w, h, ink) => { c.fillStyle = ink; c.fillRect(x, y, w, h); };
  function band(c, y, name, ink, ground, second = ink, w = c.canvas.width) {
    ROWS[name].forEach((row, j) => { for (let x = 0; x < w; x++) { const n = row.length, k = row[((x - (w >> 1)) % n + n) % n]; if (k === '.' ? ground : true) dot(c, x, y + j, 1, 1, k === '#' ? ink : k === 'o' ? second : ground); } });
    return y + ROWS[name].length;
  }
  // The wide border both pages share, from top to bottom. Returns where it ends.
  function border(c, y, ground) {
    const w = c.canvas.width, W = WOOL, line = (ink, n = 1) => { dot(c, 0, y, w, n, ink); y += n; };
    y = band(c, y, 'zig', W.orange, ground); line(W.orange, 3); y = band(c, y, 'leaf', W.night, W.orange, W.yellow); line(W.orange, 2); line(W.white);
    y = band(c, y, 'dot', W.white, W.orange); line(W.white); line(W.pink, 1); y = band(c, y, 'book', W.white, W.plum, W.pink); line(W.pink, 1);
    y = band(c, y, 'zig', W.yellow, W.night); line(W.night, 2); line(W.blue, 1); y = band(c, y, 'leaf', W.yellow, W.blue, W.pink); line(W.blue, 1);
    return y;
  }
  // Jersey 10 is drawn on a grid: at this size each of its pixels is one stitch
  const LETTER = 1400 / 75, FONT = `${LETTER}px Jersey`;
  const measure = (() => { const c = document.createElement('canvas').getContext('2d'); return (t) => { c.font = FONT; return c.measureText(t).width; }; })();
  function lines(text, room) {
    const all = [''];
    for (const w of text.split(' ')) { const next = (all.at(-1) + ' ' + w).trim(); if (measure(next) <= room || !all.at(-1)) all[all.length - 1] = next; else all.push(w); }
    return all;
  }
  function write(c, text, x, y, ink) {
    const o = document.createElement('canvas'), g = o.getContext('2d', { willReadFrequently: true });
    o.width = c.canvas.width; o.height = 20; g.font = FONT; g.fillText(text, x, 14);
    const d = g.getImageData(0, 0, o.width, 20).data;
    c.fillStyle = ink;
    for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 110) c.fillRect(i / 4 % o.width, y - 14 + Math.floor(i / 4 / o.width), 1, 1);
  }

  // ---- The fabric ----
  const FRAGMENT = `precision highp float;uniform vec2 R,M,G,P;uniform float C,D,S,A,K;uniform sampler2D T;
float h(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
void main(){vec2 p=vec2(gl_FragCoord.x,R.y-gl_FragCoord.y);
vec2 v=(p-M)/D;float r=length(v),g=S*exp(-r*r/16000.);p-=v*D*.16*g;
vec2 u=(p-P)/D;float q=length(u),e=q-A*620.;p-=u/(q+1.)*D*9.*exp(-e*e/2600.)*(1.-A)*step(A,.999);
vec2 s=vec2(C,C*${TALL}),c=floor(p/s),f=fract(p/s);float x=abs(f.x-.5),y=f.y+x*.95-.24;c.y+=step(1.,y)-step(y,0.);y=fract(y);
if(c.y>K||(c.y>K-1.&&c.x>fract(K)*G.x)){gl_FragColor=vec4(0);return;}
float a=h(c),w=1.-pow(abs(x-.25)/.25,2.4),l=1.-pow(abs(y-.5)*2.,3.),b=w*(.55+.45*l);
float z=sin((x*1.4+y*.9)*30.)*.07+(h(floor(p)+.5)-.5)*.08;
vec3 o=texture2D(T,(c+.5)/G).rgb*(.36+.76*b+z)*(.94+.1*a);o+=.09*pow(max(b,0.),5.)*(1.-y);
o*=1.+.15*g*clamp(dot(normalize(v+.01),vec2(-.6,-.8)),-1.,1.);gl_FragColor=vec4(o,1);}`;
  const at = { x: -9999, y: -9999 }, living = new Set();
  addEventListener('pointermove', (e) => { if (e.pointerType !== 'touch') { at.x = e.clientX; at.y = e.clientY; living.forEach((f) => f.wake()); } }, { passive: true });
  addEventListener('scroll', () => living.forEach((f) => f.wake()), { passive: true });

  // `paint(c, w, h)` draws the picture, `cell()` is the width of a stitch, `grow` knits it row by row the first time.
  function fabric(canvas, { cell, paint, grow = false }) {
    const picture = document.createElement('canvas'), c = picture.getContext('2d', { willReadFrequently: true });
    let gl, at_, run = 0, seen = false, ready = false, born = 0, tug = null, x = -9999, y = -9999, soft = 0, w = 0, h = 0, dpr = 1, size = 7;
    const start = () => {
      gl = canvas.getContext('webgl', { antialias: false, powerPreference: 'low-power' });
      if (!gl) return false;
      const make = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); return s; }, p = gl.createProgram();
      gl.attachShader(p, make(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}')); gl.attachShader(p, make(gl.FRAGMENT_SHADER, FRAGMENT));
      gl.bindAttribLocation(p, 0, 'a'); gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return false;
      gl.useProgram(p); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      at_ = Object.fromEntries([...'RMGPCDSAK'].map((n) => [n, gl.getUniformLocation(p, n)]));
      return true;
    };
    function draw(now) {
      run = 0;
      if (!ready || !seen) return;
      const box = canvas.getBoundingClientRect(), tx = at.x - box.x, ty = at.y - box.y, over = !calm.matches && tx > -80 && ty > -80 && tx < box.width + 80 && ty < box.height + 80;
      if (over && soft < .02) { x = tx; y = ty; }
      if (over) { x += (tx - x) * .16; y += (ty - y) * .16; }
      soft += ((over ? 1 : 0) - soft) * .1;
      const age = tug ? (now - tug.t) / 1100 : 1, old = grow && !calm.matches ? Math.min(1, (now - (born ||= now)) / 1300) : 1;
      if (age >= 1) tug = null;
      gl.uniform2f(at_.R, canvas.width, canvas.height); gl.uniform2f(at_.G, picture.width, picture.height); gl.uniform2f(at_.M, x * dpr, y * dpr);
      gl.uniform2f(at_.P, tug ? tug.x * dpr : -9999, tug ? tug.y * dpr : -9999); gl.uniform1f(at_.A, Math.min(1, age)); gl.uniform1f(at_.S, soft);
      gl.uniform1f(at_.C, size * dpr); gl.uniform1f(at_.D, dpr); gl.uniform1f(at_.K, old < 1 ? old * old * (picture.height + 1) : 1e6);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      if (tug || old < 1 || (over && Math.hypot(tx - x, ty - y) > .4) || Math.abs(soft - (over ? 1 : 0)) > .01) wake();
    }
    const wake = () => { if (!run && seen && ready) run = requestAnimationFrame(draw); };
    function redraw() {
      w = canvas.clientWidth; h = canvas.clientHeight;
      if (!w || !h || !gl || gl.isContextLost()) return;
      dpr = Math.min(2, devicePixelRatio || 1); size = cell();
      canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
      picture.width = Math.ceil(w / size); picture.height = Math.ceil(h / size / TALL);
      paint(c, picture.width, picture.height, size);
      gl.viewport(0, 0, canvas.width, canvas.height); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, picture);
      ready = true;
      // Drawn right away: a canvas that changed its size is empty until then
      if (seen) { cancelAnimationFrame(run); draw(performance.now()); }
    }
    if (!start()) return null;
    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); ready = false; });
    canvas.addEventListener('webglcontextrestored', () => { if (start()) redraw(); });
    new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake(); }).observe(canvas);
    new ResizeObserver(() => { if (canvas.clientWidth !== w || canvas.clientHeight !== h) redraw(); }).observe(canvas);
    calm.addEventListener('change', wake);
    const me = { redraw, wake, tug(px, py) { if (calm.matches) return; tug = { x: px, y: py, t: performance.now() }; wake(); } };
    living.add(me); redraw();
    canvas.parentElement.addEventListener('pointerdown', (e) => { const b = canvas.getBoundingClientRect(); me.tug(e.clientX - b.x, e.clientY - b.y); });
    return me;
  }

  // ---- A small piece that never moves, as a picture ----
  const chance = (x, y) => { const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453; return n - Math.floor(n); };
  function patch(cols, rows, size, paint) {
    const s = document.createElement('canvas'), c = s.getContext('2d', { willReadFrequently: true }), o = document.createElement('canvas'), g = o.getContext('2d');
    s.width = cols; s.height = rows; paint(c, cols, rows);
    const src = c.getImageData(0, 0, cols, rows).data, tall = size * TALL, W = o.width = Math.round(cols * size), H = o.height = Math.round(rows * tall), out = g.createImageData(W, H), d = out.data;
    for (let j = 0, i = 0; j < H; j++) for (let k = 0; k < W; k++, i += 4) {
      const cx = Math.floor(k / size), x = Math.abs((k + .5) / size - cx - .5);
      let cy = Math.floor(j / tall), y = (j + .5) / tall - cy + x * .95 - .24;
      if (y >= 1) { cy++; y--; } else if (y < 0) { cy--; y++; }
      cy = (cy + rows) % rows;
      const b = (1 - (Math.abs(x - .25) / .25) ** 2.4) * (.55 + .45 * (1 - Math.abs((y - .5) * 2) ** 3)), z = Math.sin((x * 1.4 + y * .9) * 30) * .07 + (chance(k, j) - .5) * .08;
      const m = (.36 + .76 * b + z) * (.94 + .1 * chance(cx, cy)), up = 23 * Math.max(b, 0) ** 5 * (1 - y), n = (cy * cols + Math.min(cx, cols - 1)) * 4;
      d[i] = src[n] * m + up; d[i + 1] = src[n + 1] * m + up; d[i + 2] = src[n + 2] * m + up; d[i + 3] = 255;
    }
    g.putImageData(out, 0, 0);
    return o;
  }

  // The logo, for patches
  const E = ['.......######...', '......########..', '....###########.', '...######..#####', '..#####......###', '..####.......###', '.####........###', '.###############', '.###############', '###############.', '####........#...', '####......####..', '.#############..', '.###########....', '...#######......'];
  const e = (c, x, y, ink) => E.forEach((r, j) => [...r].forEach((k, i) => { if (k === '#') dot(c, x + i, y + j, 1, 1, ink); }));

  const leaf = (x, y) => ({ '#': 1, o: 2 })[ROWS.leaf[y % 14]?.[x % 14]] || 0;

  return { leaf, WOOL, FONT, TALL, calm, dot, band, border, lines, measure, write, fabric, patch, e };
})();
