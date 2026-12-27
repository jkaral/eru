// The twigs in the vase move in the wind. It bends a piece of the shelf picture (room.webp) a little: more the higher up,
// in gusts that never repeat. The vase, the shelf and the edges stay still, so the piece fits the picture around it.
// `wind(canvas)` covers the right 250 of the picture's 1440 and 360 of its 520 in height, from 120 down. It rests when
// nobody can see it, draws 30 times a second at most, and does nothing without WebGL: then the picture below it shows.
'use strict';
function wind(canvas) {
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const gl = canvas.getContext('webgl', { antialias: false, powerPreference: 'low-power' });
  if (!gl) return () => {};
  const VERTEX = 'attribute vec2 p; varying vec2 at; void main() { at = vec2(p.x + 1., 1. - p.y) * vec2(125., 180.); gl_Position = vec4(p, 0., 1.); }';
  const PIECE = `precision highp float; varying vec2 at; uniform sampler2D room; uniform float t;
    float dice(vec2 p) { p = fract(p * vec2(.1031, .1030)); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x); }
    float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
      return mix(mix(dice(i), dice(i + vec2(1., 0.)), f.x), mix(dice(i + vec2(0., 1.)), dice(i + 1.), f.x), f.y) * 2. - 1.; }
    void main() {
      float up = clamp((272. - at.y) / 180., 0., 1.);
      float still = smoothstep(0., 34., at.x) * smoothstep(0., 22., 250. - at.x) * smoothstep(0., 26., at.y);
      float gust = .62 + .38 * noise(vec2(t * .22, 7.));
      float sway = noise(vec2(t * .7 - at.y * .004, 3.)) + .45 * sin(t * 1.9 + at.x * .012);
      vec2 leaf = vec2(noise(vec2(at.x * .045 - t * 1.1, at.y * .045 + t * .35)), noise(vec2(at.x * .045 + 40., at.y * .045 - t * .9)));
      vec2 move = vec2(sway * 14. * pow(up, 1.5), abs(sway) * 1.6 * up * up) + leaf * 5. * smoothstep(0., .22, up);
      gl_FragColor = texture2D(room, (vec2(1190., 120.) + at - move * gust * still) / vec2(1440., 520.));
    }`;
  const program = gl.createProgram();
  for (const [kind, code] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, PIECE]]) {
    const s = gl.createShader(kind); gl.shaderSource(s, code); gl.compileShader(s); gl.attachShader(program, s);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return () => {};
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const p = gl.getAttribLocation(program, 'p'); gl.enableVertexAttribArray(p);
  gl.vertexAttribPointer(p, 2, gl.FLOAT, false, 0, 0);
  const time = gl.getUniformLocation(program, 't');
  let ready = false, seen = false, waiting = 0, last = 0;
  const frame = (now) => {
    waiting = 0;
    if (!ready || !seen || calm.matches || !canvas.isConnected) { canvas.hidden = calm.matches || !ready; return; }
    waiting = requestAnimationFrame(frame);
    if (now - last < 32) return;
    last = now;
    const w = Math.round(canvas.clientWidth * Math.min(devicePixelRatio, 2)), h = Math.round(w * 360 / 250);
    if (w && canvas.width !== w) { canvas.width = w; canvas.height = h; gl.viewport(0, 0, w, h); }
    gl.uniform1f(time, now / 1000 % 3600);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    canvas.style.opacity = 1;
  };
  const blow = () => { canvas.hidden = calm.matches; if (!waiting) waiting = requestAnimationFrame(frame); };
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) blow(); }).observe(canvas);
  calm.addEventListener('change', blow);
  const room = new Image();
  room.onload = () => {
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, room);
    for (const [k, v] of [[gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_MIN_FILTER, gl.LINEAR]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    ready = true; blow();
  };
  room.src = '/room.webp';
  return blow;
}
