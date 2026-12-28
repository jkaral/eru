/*!
 * Liquid glass for the bar at the top of eru's website.
 *
 * A plain JavaScript port of LiquidGlassSkill (https://github.com/stormaref/LiquidGlassSkill),
 * Copyright (c) 2026 Aref Azizian, MIT. Its refraction field is a port of the fragment shader in
 * liquid-glass-js (https://github.com/dashersw/liquid-glass-js), Copyright (c) 2025 Armagan Amcalar, MIT.
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
 * documentation files (the "Software"), to deal in the Software without restriction, including without limitation
 * the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
 * permit persons to whom the Software is furnished to do so, subject to the following conditions: The above copyright
 * notice and this permission notice shall be included in all copies or substantial portions of the Software. THE
 * SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
 * WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
 * COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
 * OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
 */
(() => {
  const nav = document.querySelector('.nav'), bar = nav.firstElementChild;

  // Dark letters on light glass, light letters where the page behind it is dark
  const dark = document.querySelectorAll('.hero, .pro, #what, .apps, .faq, .end, footer');
  const white = document.querySelectorAll('.v, .belt'), win = document.querySelector('.win'); // white boxes inside those dark parts
  let queued = false;
  const tone = () => {
    queued = false;
    const y = bar.getBoundingClientRect(), mid = y.top + y.height / 2, under = (parts) => [...parts].some((d) => { const r = d.getBoundingClientRect(); return r.top <= mid && r.bottom > mid; });
    // The picture of the window is white near its lower edge
    const w = win?.getBoundingClientRect(), low = w && innerWidth > 820 && mid > w.top + w.height * .84 && mid < w.bottom;
    nav.classList.toggle('dim', under(dark) && !under(white) && !low);
  };
  const ask = () => { if (!queued) { queued = true; requestAnimationFrame(tone); } };
  addEventListener('scroll', ask, { passive: true }); addEventListener('resize', ask); tone();

  // Only Chromium can bend a backdrop with an SVG filter. Safari accepts the rule and then paints nothing, so ask for
  // the engine, not the feature. Everyone else keeps the frosted glass in style.css.
  const brands = navigator.userAgentData?.brands;
  if (!(brands ? brands.some((b) => /Chrom|Edge/.test(b.brand)) : /Chrome\//.test(navigator.userAgent))) return;

  const NS = 'http://www.w3.org/2000/svg', BLUR = 3;
  const make = (tag, attrs, ...kids) => { const n = document.createElementNS(NS, tag); Object.entries(attrs).forEach(([k, v]) => n.setAttribute(k, v)); n.append(...kids); return n; };
  const defs = make('defs', {}), box = make('svg', { width: 0, height: 0, style: 'position:fixed', 'aria-hidden': true }, defs);
  document.body.append(box);

  // How far each pixel's view is pushed, most of all right at the rim, as the red (x) and green (y) of a picture
  function bake(w, h, radius) {
    const ss = Math.max(.25, Math.min(2, 1400 / w)), W = Math.round(w * ss), H = Math.round(h * ss), r = radius * ss, short = Math.min(w, h);
    const dx = new Float32Array(W * H), dy = new Float32Array(W * H);
    let most = 0;
    for (let y = 0, i = 0; y < H; y++) for (let x = 0; x < W; x++, i++) {
      const cx = (x + .5) / W, cy = (y + .5) / H, tx = Math.abs(x + .5 - W / 2) - (W / 2 - r), ty = Math.abs(y + .5 - H / 2) - (H / 2 - r);
      const deep = Math.max(r - Math.hypot(Math.max(tx, 0), Math.max(ty, 0)) - Math.min(Math.max(tx, ty), 0), 0) / ss;
      const rim = Math.exp(-deep * 1.7), len = Math.hypot(cx - .5, cy - .5) || 1, nx = (cx - .5) / len, ny = (cy - .5) / len;
      const push = Math.exp(-deep * .5) * .015 + rim * .028 + Math.exp(-Math.max(Math.min(cx, 1 - cx), Math.min(cy, 1 - cy)) * short * .3) * .06;
      const ripple = Math.sin(deep / short * 25) * .26 * rim;
      dx[i] = (nx * push - ny * ripple) * innerWidth; dy[i] = (ny * push + nx * ripple) * innerHeight;
      most = Math.max(most, Math.abs(dx[i]), Math.abs(dy[i]));
    }
    // 128 of 255 is not quite the middle, so take that drift out or the whole bar shifts what is behind it
    const scale = Math.max(most * 2, 1e-4), drift = scale * (128 / 255 - .5), canvas = document.createElement('canvas');
    canvas.width = W; canvas.height = H;
    const cx = canvas.getContext('2d'), img = cx.createImageData(W, H);
    for (let i = 0; i < W * H; i++) {
      img.data[i * 4] = Math.round(255 * (.5 + (dx[i] - drift) / scale)); img.data[i * 4 + 1] = Math.round(255 * (.5 + (dy[i] - drift) / scale));
      img.data[i * 4 + 2] = 128; img.data[i * 4 + 3] = 255;
    }
    cx.putImageData(img, 0, 0);
    return [canvas.toDataURL(), scale];
  }

  let made = '', count = 0;
  function build() {
    const w = bar.offsetWidth, h = bar.offsetHeight, key = [w, h, innerWidth, innerHeight].join();
    if (w < 2 || h < 2 || key === made) return;
    made = key;
    const [href, scale] = bake(w, h, Math.min(w, h) / 2), room = scale / 2 + 3 * BLUR, id = `glass-${count++}`;
    defs.replaceChildren(make('filter', { id, x: `${-room / w * 100}%`, y: `${-room / h * 100}%`, width: `${100 + room / w * 200}%`, height: `${100 + room / h * 200}%`, 'color-interpolation-filters': 'sRGB' },
      make('feImage', { href, x: 0, y: 0, width: w, height: h, preserveAspectRatio: 'none', result: 'map' }),
      make('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale, xChannelSelector: 'R', yChannelSelector: 'G' }),
      make('feGaussianBlur', { stdDeviation: BLUR }),
      make('feColorMatrix', { type: 'saturate', values: 1.4 })));
    bar.style.backdropFilter = `url(#${id})`;
  }
  let later;
  new ResizeObserver(() => { clearTimeout(later); later = setTimeout(build, made ? 180 : 0); }).observe(bar);
  addEventListener('resize', () => { clearTimeout(later); later = setTimeout(build, 180); });
})();
