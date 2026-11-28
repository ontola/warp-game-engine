export const identity = () => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
export const add = (a, b) => a.map((v, i) => v + b[i]);
export const sub = (a, b) => a.map((v, i) => v - b[i]);
export const scale = (a, k) => a.map((v) => v * k);
export const dot = (a, b) => a.reduce((s, v, i) => s + v * b[i], 0);
export const cross = (a, b) => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export const unit = (a) => scale(a, 1 / (Math.hypot(...a) || 1));
export const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
export function multiply(a, b) {
  const m = new Float32Array(16);
  for (let c = 0; c < 4; c++)
    for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) m[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return m;
}
export function transform(pos, q = [0, 0, 0, 1], s = [1, 1, 1]) {
  const [x, y, z, w] = q,
    a = x * x,
    b = y * y,
    c = z * z;
  return new Float32Array([
    (1 - 2 * (b + c)) * s[0],
    2 * (x * y + w * z) * s[0],
    2 * (x * z - w * y) * s[0],
    0,
    2 * (x * y - w * z) * s[1],
    (1 - 2 * (a + c)) * s[1],
    2 * (y * z + w * x) * s[1],
    0,
    2 * (x * z + w * y) * s[2],
    2 * (y * z - w * x) * s[2],
    (1 - 2 * (a + b)) * s[2],
    0,
    ...pos,
    1,
  ]);
}
export function viewProjection(eye, target, aspect) {
  const z = unit(sub(eye, target)),
    x = unit(cross([0, 1, 0], z)),
    y = cross(z, x);
  const view = new Float32Array([
    x[0],
    y[0],
    z[0],
    0,
    x[1],
    y[1],
    z[1],
    0,
    x[2],
    y[2],
    z[2],
    0,
    -dot(x, eye),
    -dot(y, eye),
    -dot(z, eye),
    1,
  ]);
  const f = 1 / Math.tan((62 * Math.PI) / 360),
    near = 0.16,
    far = 420;
  const projection = new Float32Array([
    f / aspect,
    0,
    0,
    0,
    0,
    f,
    0,
    0,
    0,
    0,
    (far + near) / (near - far),
    -1,
    0,
    0,
    (2 * far * near) / (near - far),
    0,
  ]);
  return multiply(projection, view);
}
export function interpolate(a, b, t) {
  const sign = dot(a.rot, b.rot) < 0 ? -1 : 1;
  return {
    ...b,
    pos: mix(a.pos, b.pos, t),
    rot: unit(mix(a.rot, scale(b.rot, sign), t)),
    wheels: b.wheels.map((w, i) => ({
      ...w,
      center: mix(a.wheels[i].center, w.center, t),
      spin:
        a.wheels[i].spin +
        Math.atan2(Math.sin(w.spin - a.wheels[i].spin), Math.cos(w.spin - a.wheels[i].spin)) * t,
    })),
  };
}
