// Blocks: every pixel is a block that can stand up. The website and eru's window (ui.rs serves this file) draw their ground with it.
// Someone draws a small black picture, one pixel for each block; the lighter a pixel, the higher its block. Single
// blocks pop up around the cursor, and a press makes many jump at once. It only works while something moves; blocks at rest cost nothing.
'use strict';
const Blocks = (() => {
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  // ---- Pictures of 14 by 14 blocks ----
  const PICTURES = {
    leaf: ['..........####', '.......#######', '.....####.####', '....####.#####', '...####.######', '..####.######.', '..###.#######.', '..##.#######..', '..#.#######...', '...#######....', '..#..###......', '.##...........', '##............', '#.............'],
    pi: ['..............', '.############.', '##############', '##.##....##...', '...##....##...', '...##....##...', '...##....##...', '...##....##...', '...##....##...', '..###....##...', '..##.....##..#', '.###.....#####', '.##.......###.', '..............'],
    atom: ['.....####.....', '....##..##....', '.####....####.', '##..##..##..##', '#....####....#', '#...##..##...#', '##.##.##.##.##', '##.##.##.##.##', '#...##..##...#', '#....####....#', '##..##..##..##', '.####....####.', '....##..##....', '.....####.....'],
    flask: ['....######....', '.....#..#.....', '.....#..#.....', '.....#..#.....', '.....#..#.....', '....##..##....', '....#....#....', '...##....##...', '...#......#...', '..##########..', '..##########..', '.############.', '.############.', '..##########..'],
    temple: ['......##......', '....######....', '..##########..', '##############', '..............', '.##..##..##...', '.##..##..##...', '.##..##..##...', '.##..##..##...', '.##..##..##...', '.##..##..##...', '..............', '.###########..', '##############'],
    book: ['..............', '.#####..#####.', '#######.######', '#.....###....#', '#.###..#.###.#', '#......#.....#', '#.###..#.###.#', '#......#.....#', '#.###..#.###.#', '#......#.....#', '#####..#.#####', '.....#####....', '......###.....', '..............'],
    peaks: ['..............', '......#.......', '.....###......', '....##.##.....', '....#...#..#..', '...##.#.####..', '...#######.##.', '..#####.##..#.', '..#####.######', '.######.######', '.#############', '##############', '##############', '..............'],
    coins: ['...........##.', '..........####', '..........####', '......##...##.', '.....####.....', '.....####..##.', '.##...##..####', '####......####', '####..##...##.', '.##..####.....', '.....####..##.', '.##...##..####', '####......####', '.##........##.'],
    code: ['..............', '..............', '...#......#...', '..##..##..##..', '.##...##...##.', '##....##....##', '#....##......#', '#....##......#', '##...##.....##', '.##..##....##.', '..##.##...##..', '...#......#...', '..............', '..............'],
    note: ['.....#########', '.....#########', '.....##.....##', '.....#########', '.....##.....##', '.....##.....##', '.....##.....##', '.....##.....##', '.....##.....##', '..#####..#####', '.######.######', '.######.######', '..####...####.', '..............'],
    speech: ['.############.', '##############', '##..........##', '##.########.##', '##..........##', '##.######...##', '##..........##', '##############', '.############.', '...####.......', '...###........', '...##.........', '...#..........', '..............'],
    diamond: ['......##......', '.....####.....', '....##..##....', '...##....##...', '..##..##..##..', '.##..####..##.', '##..######..##', '##..######..##', '.##..####..##.', '..##..##..##..', '...##....##...', '....##..##....', '.....####.....', '......##......'],
    rings: ['....######....', '..##......##..', '.#..........#.', '.#...####...#.', '#...#....#...#', '#..#......#..#', '#..#..##..#..#', '#..#..##..#..#', '#..#......#..#', '#...#....#...#', '.#...####...#.', '.#..........#.', '..##......##..', '....######....'],
    stairs: ['...........###', '...........###', '..............', '........######', '........######', '..............', '.....#########', '.....#########', '..............', '..############', '..############', '..............', '##############', '##############'],
    waves: ['..............', '..##....##....', '.####..####..#', '##..####..####', '#....##....##.', '..............', '..##....##....', '.####..####..#', '##..####..####', '#....##....##.', '..............', '..##....##....', '.####..####..#', '##..####..####'],
    plus: ['.....####.....', '.....####.....', '.....####.....', '.....####.....', '.....####.....', '##############', '##############', '##############', '##############', '.....####.....', '.....####.....', '.....####.....', '.....####.....', '.....####.....'],
    glass: ['##############', '##############', '.##........##.', '..##......##..', '...########...', '....######....', '......##......', '......##......', '....##..##....', '...##.##.##...', '..##.####.##..', '.##.######.##.', '##############', '##############'],
    checks: ['####....####..', '####....####..', '####....####..', '####....####..', '....####....##', '....####....##', '....####....##', '....####....##', '####....####..', '####....####..', '####....####..', '####....####..', '....####....##', '....####....##'],
    arrow: ['.......###....', '........###...', '.........###..', '..........###.', '##############', '##############', '##############', '..........###.', '.........###..', '........###...', '.......###....', '..............', '#############.', '#############.'],
    dials: ['..............', '...##.........', '##.##.########', '##.##.########', '...##.........', '.........##...', '########.##.##', '########.##.##', '.........##...', '.....##.......', '####.##.######', '####.##.######', '.....##.......', '..............'],
    find: ['...#####......', '..#######.....', '.##.....##....', '##.......##...', '##.......##...', '##.......##...', '##.......##...', '.##.....##....', '..#######.....', '...#######....', '........####..', '.........####.', '..........####', '...........##.'],
    e: ['.......######...', '......########..', '....###########.', '...######..#####', '..#####......###', '..####.......###', '.####........###', '.###############', '.###############', '###############.', '####........#...', '####......####..', '.#############..', '.###########....', '...#######......'],
  };
  const dot = (c, x, y, w = 1, h = 1, ink = '#fff') => { c.fillStyle = ink; c.fillRect(x, y, w, h); };
  const stamp = (c, name, x, y, size = 1, ink) => PICTURES[name].forEach((row, j) => [...row].forEach((k, i) => { if (k === '#') dot(c, x + i * size, y + j * size, size, size, ink); }));
  // The brain at the top of the website, seen from the side: 58 by 41 blocks. `c` gets the heights and `inks` the colours
  const PARTS = [[8, 19, '#ff5f52'], [17, 7, '#ff9736'], [32, 4, '#ffd52e'], [47, 11, '#35d493'], [29, 17, '#ff86c0'], [44, 23, '#78d2ff'], [18, 29, '#b497ff']];
  function brain(c, inks, x, y) {
    const oval = (i, j, X, Y, a, b) => ((i - X) / a) ** 2 + ((j - Y) / b) ** 2;
    const put = (i, j, high, ink, dark) => {
      const n = parseInt(ink.slice(1), 16), v = Math.round(255 * high);
      dot(c, x + i, y + j, 1, 1, `rgb(${v},${v},${v})`); dot(inks, x + i, y + j, 1, 1, `rgb(${[16, 8, 0].map((k) => Math.round((n >> k & 255) * (dark ? .68 : 1)))})`);
    };
    for (let j = 0; j < 41; j++) for (let i = 0; i < 58; i++) {
      const a = i + .5, b = j + .5, d = Math.min(oval(a, b, 29, 16, 28, 15.5), oval(a, b, 19, 14, 17, 13), oval(a, b, 41, 15, 16.5, 13), oval(a, b, 21, 26, 14, 8));
      if (d < 1) {
        // The part it belongs to, with a wavy edge, and the folds that run through it
        const u = a + Math.sin(b * .55) * 1.6, v = b + Math.sin(a * .5) * 1.6;
        const [one, two] = PARTS.map(([X, Y, ink], k) => ({ far: Math.hypot(u - X, (v - Y) * 1.15), ink, k })).sort((p, q) => p.far - q.far);
        const turn = one.k * 1.1 + .4, along = u * Math.cos(turn) + v * Math.sin(turn), across = -u * Math.sin(turn) + v * Math.cos(turn);
        const edge = two.far - one.far < 1.5, fold = Math.cos((across + Math.sin(along * .5) * 1.7) * .95) > .7;
        put(i, j, .42 + .55 * Math.sqrt(1 - d) - (edge ? .3 : fold ? .17 : 0), one.ink, edge || fold);
      } else if (oval(a, b, 43, 32, 10.5, 6) < 1) put(i, j, .46 - (j % 2 ? .1 : 0), '#ff9736', j % 2);
      else if (a > 28 && a < 34 + (b - 34) * .15 && b > 28) put(i, j, .3, '#ff86c0');
    }
  }

  // ---- The ground ----
  // Each pixel looks along a slanted line until it meets a block, then towards the light to see if another block is in the way
  const FRAGMENT = `precision highp float;uniform vec2 R,G;uniform float C,K,W,F;uniform sampler2D T,V;
float n1(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float pic(vec2 c){return c.x<0.||c.y<0.||c.x>=G.x||c.y>=G.y?0.:texture2D(T,(c+.5)/vec2(G.x,G.y*2.)).r;}
// The colours lie under the heights in the same picture. Black is no colour: those blocks are blue
vec3 ink(vec2 c){return c.x<0.||c.y<0.||c.x>=G.x||c.y>=G.y?vec3(0):texture2D(T,(c+.5+vec2(0.,G.y))/vec2(G.x,G.y*2.)).rgb;}
// F sends waves through the picture: its blocks go up and down, one column after the other
float swell(vec2 c){return F*sin(c.x*.24+c.y*.09-W*2.8);}
// V says how far each block has popped up. Rays start at a height of 10.5, so no block may be higher
float pop(vec2 c){return c.x<0.||c.y<0.||c.x>=G.x||c.y>=G.y?0.:texture2D(V,(c+.5)/G).r*5.;}
float H(vec2 c){return min(10.3,pic(c)*(5.+swell(c)*2.5)*smoothstep(0.,.45,K*1.45-n1(c+3.)*.45)+n1(c)*.2+.6+pop(c));}
void main(){vec2 p=vec2(gl_FragCoord.x,R.y-gl_FragCoord.y)/C;vec3 rd=normalize(vec3(.34,-.62,-1.05)),o=vec3(p,0.)-rd*10.5;vec2 c=floor(o.xy),st=sign(rd.xy),tm=((c+max(st,0.))-o.xy)/rd.xy,td=abs(1./rd.xy);float t=0.;vec3 n=vec3(0,0,1);
for(int i=0;i<26;i++){float h=H(c);if(o.z+rd.z*t<=h)break;float u=(h-o.z)/rd.z;if(u<=min(tm.x,tm.y)){t=u;n=vec3(0,0,1);break;}if(tm.x<tm.y){t=tm.x;tm.x+=td.x;c.x+=st.x;n=vec3(-st.x,0,0);}else{t=tm.y;tm.y+=td.y;c.y+=st.y;n=vec3(0,-st.y,0);}}
vec3 q=o+rd*t,L=normalize(vec3(-.75,-.42,.62)),s=q+n*.02;vec2 e=floor(s.xy),g=sign(L.xy),a=((e+max(g,0.))-s.xy)/L.xy,b=abs(1./L.xy);float lit=1.;
for(int i=0;i<12;i++){float u;if(a.x<a.y){u=a.x;a.x+=b.x;e.x+=g.x;}else{u=a.y;a.y+=b.y;e.y+=g.y;}if(s.z+L.z*u>8.7)break;if(s.z+L.z*u<H(e)){lit=0.;break;}}
float l=max(dot(n,L),0.)*lit;vec3 k=mix(vec3(.012,.05,.42),vec3(.07,.19,.88),clamp(l*1.55+.16+.25*n.z,0.,1.));k=mix(k,vec3(.36,.5,1.)*(1.+swell(c)*.22),smoothstep(.1,.8,pic(c))*n.z*(.35+.65*lit)*.8*min(1.,K*1.2));
// Popped blocks catch more light
k=mix(k,vec3(.42,.56,1.),smoothstep(.9,3.2,pop(c))*n.z*(.4+.6*lit)*.8);
vec3 z=ink(c);if(z.r+z.g+z.b>.02)k=mix(k,z*(n.z>.5?.62+.38*lit:n.y>.5?.42:.55),min(1.,K*1.2));
vec2 f=abs(fract(q.xy)-.5);k*=1.-.16*step(.44,max(f.x,f.y))*n.z;gl_FragColor=vec4(k,1);}`;
  const at = { x: -9999, y: -9999, when: -9999 }, living = new Set();
  addEventListener('pointermove', (e) => { if (e.pointerType !== 'touch') { at.x = e.clientX; at.y = e.clientY; at.when = performance.now(); if (!calm.matches) living.forEach((f) => f.wake()); } }, { passive: true });

  // `paint(c, w, h, px, inks)` draws the picture, and on `inks` the colours of blocks that aren't blue. `cell()` is the width of a block. `rise` lets the picture stand up the first time, `wave` keeps
  // waves running through it for as long as it is on the screen.
  function field(canvas, { cell: size, paint, rise = false, wave = false }) {
    const picture = document.createElement('canvas'), c = picture.getContext('2d', { willReadFrequently: true }), colours = document.createElement('canvas'), inks = colours.getContext('2d'), both = document.createElement('canvas'), all = both.getContext('2d', { willReadFrequently: true });
    let gl, u, run = 0, seen = false, ready = false, born = 0, pops = [], owed = 0, popped = new Uint8Array(1), x = -999, y = -999, near = false, clock = 0, last = 0, slow = 0, stuck = 0, drawn = false, w = 0, h = 0, px = 10;
    const start = () => {
      gl = canvas.getContext('webgl', { antialias: false, powerPreference: 'low-power' });
      if (!gl) return false;
      const make = (type, text) => { const s = gl.createShader(type); gl.shaderSource(s, text); gl.compileShader(s); return s; }, p = gl.createProgram();
      gl.attachShader(p, make(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}')); gl.attachShader(p, make(gl.FRAGMENT_SHADER, FRAGMENT));
      gl.bindAttribLocation(p, 0, 'a'); gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return false;
      gl.useProgram(p); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      for (const unit of [1, 0]) {
        gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
        for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      }
      gl.uniform1i(gl.getUniformLocation(p, 'V'), 1);
      u = Object.fromEntries([...'RGCKWF'].map((n) => [n, gl.getUniformLocation(p, n)]));
      return true;
    };
    // One block, somewhere less than `far` blocks from X, Y, that jumps up and falls back
    const pop = (X, Y, far) => {
      const turn = Math.random() * 6.283, d = Math.sqrt(Math.random()) * far, i = Math.floor(X + Math.cos(turn) * d), j = Math.floor(Y + Math.sin(turn) * d);
      if (i >= 0 && j >= 0 && i < picture.width && j < picture.height) pops.push({ i, j, age: 0, life: .4 + Math.random() * .5, high: 1.8 + Math.random() * 3 });
    };
    function lift(step) {
      popped.fill(0);
      pops = pops.filter((p) => (p.age += step) < p.life && p.i < picture.width && p.j < picture.height);
      for (const p of pops) { const n = p.j * picture.width + p.i; popped[n] = Math.max(popped[n], p.high * Math.sin(p.age / p.life * Math.PI) * 51); }
      gl.activeTexture(gl.TEXTURE1); gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.LUMINANCE, picture.width, picture.height, 0, gl.LUMINANCE, gl.UNSIGNED_BYTE, popped);
      gl.activeTexture(gl.TEXTURE0);
    }
    function draw(now, force) {
      run = 0;
      if (!ready || !seen) return;
      const flow = wave && !calm.matches && stuck < 5;
      if (!force && now - last < (slow < 6 ? 30 : 140)) return wake(); // about 30 pictures a second are enough for blocks
      const box = canvas.getBoundingClientRect(), tx = (at.x - box.x) / px, ty = (at.y - box.y) / px, busy = pops.length > 0;
      // No new blocks pop up a moment after the cursor stops
      const over = !calm.matches && slow < 6 && now - at.when < 1100 && tx > -4 && ty > -4 && tx < w / px + 4 && ty < h / px + 4;
      // Nothing moves and it is drawn already: nothing to do
      if (!force && drawn && !over && !busy && !flow && !(rise && !calm.matches && now - born < 1300)) return;
      // Without a graphics card a picture can take half a second. The waves stop there
      if (flow && !force) stuck = now - last > 450 ? stuck + 1 : Math.max(0, stuck - 1);
      // A computer that can't keep up gets blocks that lie still, and slower waves, instead of a slow window
      if ((busy || flow) && !force) slow = now - last > 90 ? slow + 1 : Math.max(0, slow - 1);
      // After a rest the first step is a small one
      const step = busy || flow ? Math.min(.1, (now - last) / 1000) : .03;
      last = now; clock = (clock + step) % 1000;
      if (over && !near) { x = tx; y = ty; }
      near = over;
      if (over) { x += (tx - x) * .3; y += (ty - y) * .3; for (owed += step * 110; owed >= 1; owed--) pop(x, y, 7); }
      if (busy || pops.length || force) lift(step);
      const up = rise && !calm.matches ? Math.min(1, (now - (born ||= now)) / 1100) : 1;
      gl.uniform2f(u.R, canvas.width, canvas.height); gl.uniform2f(u.G, picture.width, picture.height);
      gl.uniform1f(u.K, 1 - (1 - up) ** 3); gl.uniform1f(u.W, clock); gl.uniform1f(u.C, px); gl.uniform1f(u.F, flow ? 1 : 0);
      gl.drawArrays(gl.TRIANGLES, 0, 3); drawn = true;
      if (pops.length || over || up < 1 || flow) wake();
    }
    const wake = () => { if (!run && seen && ready) run = requestAnimationFrame(draw); };
    function redraw() {
      w = canvas.clientWidth; h = canvas.clientHeight;
      if (!w || !h || !gl || gl.isContextLost()) return;
      px = size(); canvas.width = w; canvas.height = h;
      picture.width = colours.width = both.width = Math.ceil(w / px); picture.height = colours.height = Math.ceil(h / px); both.height = picture.height * 2;
      popped = new Uint8Array(picture.width * picture.height);
      dot(c, 0, 0, picture.width, picture.height, '#000'); paint(c, picture.width, picture.height, px, inks);
      dot(all, 0, 0, both.width, both.height, '#000'); all.drawImage(picture, 0, 0); all.drawImage(colours, 0, picture.height);
      gl.viewport(0, 0, w, h); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, both);
      ready = true;
      // Drawn right away: a canvas that changed its size is empty until then
      if (seen) { cancelAnimationFrame(run); draw(performance.now(), true); }
    }
    if (!start()) return null;
    canvas.addEventListener('webglcontextlost', (e) => { e.preventDefault(); ready = false; });
    canvas.addEventListener('webglcontextrestored', () => { if (start()) redraw(); });
    new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake(); }).observe(canvas);
    new ResizeObserver(() => { if (canvas.clientWidth !== w || canvas.clientHeight !== h) redraw(); }).observe(canvas);
    calm.addEventListener('change', wake);
    const me = { redraw, wake, burst(X, Y) { if (calm.matches || slow >= 6 || !ready) return; for (let n = 0; n < 170; n++) pop(X / px, Y / px, 15); wake(); } };
    living.add(me); redraw();
    return me;
  }

  // ---- A small piece that never moves, as a picture ----
  // The same drawing without the popping. `inks` are the shade, the ground and the blocks that stand up.
  const chance = (x, y) => { const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453; return n - Math.floor(n); };
  const WHITE = [[118, 138, 240], [240, 243, 255], [18, 48, 224]], BLUE = [[3, 13, 107], [18, 48, 224], [92, 128, 255]], DEEP = [[4, 14, 92], [11, 34, 180], [70, 100, 240]];
  function piece(cols, rows, size, paint, inks = WHITE) {
    const s = document.createElement('canvas'), c = s.getContext('2d', { willReadFrequently: true }), out = document.createElement('canvas'), g = out.getContext('2d');
    s.width = cols; s.height = rows; dot(c, 0, 0, cols, rows, '#000'); paint(c, cols, rows);
    const src = c.getImageData(0, 0, cols, rows).data, X = out.width = Math.round(cols * size), Y = out.height = Math.round(rows * size), img = g.createImageData(X, Y), d = img.data;
    const pic = (x, y) => (x < 0 || y < 0 || x >= cols || y >= rows ? 0 : src[(y * cols + x) * 4] / 255), H = (x, y) => pic(x, y) * 3.2 + chance(x, y) * .16 + .6;
    const unit = (v) => { const l = Math.hypot(...v); return v.map((n) => n / l); }, [rx, ry, rz] = unit([.34, -.62, -1.05]), [lx, ly, lz] = unit([-.75, -.42, .62]);
    for (let j = 0, i = 0; j < Y; j++) for (let k = 0; k < X; k++, i += 4) {
      const ox = (k + .5) / size - rx * 6, oy = (j + .5) / size - ry * 6, oz = -rz * 6;
      let x = Math.floor(ox), y = Math.floor(oy), tx = (x + 1 - ox) / rx, ty = (y - oy) / ry, t = 0, n = 2;
      for (let q = 0; q < 20; q++) {
        const z = H(x, y); if (oz + rz * t <= z) break;
        const v = (z - oz) / rz; if (v <= Math.min(tx, ty)) { t = v; n = 2; break; }
        if (tx < ty) { t = tx; tx += 1 / rx; x++; n = 0; } else { t = ty; ty -= 1 / ry; y--; n = 1; }
      }
      const qx = ox + rx * t, qy = oy + ry * t, qz = oz + rz * t + (n === 2 ? .02 : 0), sx = qx - (n === 0 ? .02 : 0), sy = qy + (n === 1 ? .02 : 0);
      let a = Math.floor(sx), b = Math.floor(sy), ux = (a - sx) / lx, uy = (b - sy) / ly, lit = 1;
      for (let q = 0; q < 10; q++) { let v; if (ux < uy) { v = ux; ux -= 1 / lx; a--; } else { v = uy; uy -= 1 / ly; b--; } if (qz + lz * v > 4.5) break; if (qz + lz * v < H(a, b)) { lit = 0; break; } }
      const flat = n === 2 ? 1 : 0, l = Math.max(0, [-lx, ly, lz][n]) * lit, m = Math.min(1, Math.max(0, l * 1.55 + .16 + .25 * flat)), high = pic(x, y), up = high > .1 ? flat * (.35 + .65 * lit) * (high > .4 ? 1 : .3) : 0;
      const edge = flat && Math.max(Math.abs(qx - Math.floor(qx) - .5), Math.abs(qy - Math.floor(qy) - .5)) > .45 ? .93 : 1;
      for (let v = 0; v < 3; v++) { const base = inks[0][v] + (inks[1][v] - inks[0][v]) * m; d[i + v] = (base + (inks[2][v] - base) * up) * edge; }
      d[i + 3] = 255;
    }
    g.putImageData(img, 0, 0);
    return out;
  }

  // ---- The logo ----
  // The e never sits still: it is written, shines, hops, runs through all colours, waves and falls apart, over and over.
  // Whoever asked for less motion keeps the still one in the page.
  function logo(still) {
    const c = document.createElement('canvas'), x = c.getContext('2d'), N = 20;
    const E = ['.......wwwwww...', '......wwwwwwww..', '....wwwwwwwwwww.', '...wwwwww..wwwww', '..wwwww......www', '..wwww.......www', '.wwww........www', '.wwwwwwwwwwwwwww', '.wwwwwwwwwwwwwww', 'wwwwwwwwwwwwwww.', 'wwww........w...', 'wwww......wwww..', '.wwwwwwwwwwwww..', '.wwwwwwwwwww....', '...wwwwwww......'];
    c.width = c.height = N; c.className = still.getAttribute('class'); c.setAttribute('aria-hidden', 'true'); c.style.imageRendering = 'pixelated';
    // In the order a pen would write it: the bar first, then around to the left
    const turn = (a, b) => (Math.atan2(7.5 - b, a - 8) + 6.283) % 6.283;
    const bits = E.flatMap((row, b) => [...row].flatMap((k, a) => (k === '.' ? [] : [{ a, b, at: b > 6 && b < 10 ? a / 15 : 1.2 + turn(a, b) }]))).sort((p, q) => p.at - q.at);
    const paint = (fn) => { const plain = getComputedStyle(c).color; x.clearRect(0, 0, N, N); bits.forEach((p, i) => { const [dx, dy, ink] = fn(p, i) || [0, 99]; x.fillStyle = ink || plain; x.fillRect(Math.round(2 + p.a + dx), Math.round(3 + p.b + dy), 1, 1); }); };
    const RAINBOW = ['#ffd83d', '#ff9a3d', '#ff9ccb', '', '#7cc4ff', '#7be0b0'];
    const ACTS = {
      *write() { for (let n = 0; n <= bits.length + 6; n += 5) { paint((p, i) => i < n && [0, 0, i > n - 8 && '#ffd83d']); yield; } },
      *shine() { for (let n = -4; n < 34; n += 2) { paint((p) => { const far = Math.abs(p.a + p.b - n); return [0, 0, far < 2 ? '#ffd83d' : far < 4 && '#ffe99a']; }); yield; } },
      *hop() { for (const [y, flat] of [[0, 1], [0, 1], [-2, 0], [-3, 0], [-3, 0], [-2, 0], [0, 1], [0, 0], [-1, 0], [0, 0]]) { paint((p) => [0, flat && p.b < 7 ? y + 1 : y]); yield; } },
      *rainbow() { for (let n = 0; n < 16 + 3 * RAINBOW.length; n++) { paint((p) => [0, 0, RAINBOW[Math.floor((n - p.a) / 3)]]); yield; } },
      *wave() { for (let n = 0; n < 26; n++) { paint((p) => [0, Math.sin(n / 2 - p.a / 2.5) * 1.4]); yield; } },
      *burst() { const to = bits.map((p) => [(p.a - 8) * (.3 + Math.random()), (p.b - 7) * (.3 + Math.random())]); for (let n = 0; n <= 20; n++) { const f = Math.sin(n / 20 * Math.PI); paint((p, i) => [to[i][0] * f, to[i][1] * f, f > .5 && i % 3 === 0 && RAINBOW[i % 6]]); yield; } },
    };
    const play = (function* () { for (;;) for (const act of ['rainbow', 'shine', 'hop', 'rainbow', 'wave', 'burst', 'write']) { yield* ACTS[act](); paint(() => [0, 0]); yield; yield; yield; } })();
    let last = 0;
    const frame = (now) => { if (!c.isConnected) return; if (now - last > 65) { last = now; play.next(); } requestAnimationFrame(frame); };
    const choose = () => { if (calm.matches) c.replaceWith(still); else { still.replaceWith(c); requestAnimationFrame(frame); } };
    calm.addEventListener('change', choose); choose();
  }

  return { calm, logo, PICTURES, WHITE, BLUE, DEEP, dot, stamp, brain, field, piece };
})();
