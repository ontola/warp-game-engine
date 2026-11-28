import { identity, add, sub, scale, cross, unit, multiply, transform, viewProjection } from "./math.js";
import { program, vertexData, textureFromBlob, checkedFetch, loadCar } from "./assets.js";

const paint = [
  [0.7, 0.035, 0.025, 1],
  [0.036, 0.16, 0.67, 1],
  [0.88, 0.5, 0.025, 1],
  [0.025, 0.39, 0.105, 1],
  [0.38, 0.08, 0.66, 1],
  [0.86, 0.21, 0.015, 1],
  [0.69, 0.09, 0.3, 1],
  [0.27, 0.31, 0.36, 1],
];
const meshVS = `#version 300 es
layout(location=0) in vec3 aPos; layout(location=1) in vec3 aNormal; layout(location=2) in vec2 aUV; layout(location=5) in float aEdge;
uniform mat4 uVP,uWorld; out vec3 wPos,wNormal; out vec2 uv; out float edge;
void main(){edge=aEdge;vec4 p=uWorld*vec4(aPos,1);wPos=p.xyz;wNormal=mat3(uWorld)*aNormal;uv=aUV;gl_Position=uVP*p;}`;
const meshFS = `#version 300 es
precision highp float; in vec3 wPos,wNormal; in vec2 uv; in float edge; out vec4 frag;
uniform sampler2D uTex,uGround; uniform bool uMap; uniform int uMode; uniform vec4 uColor; uniform vec3 uEye;
void main(){
 vec4 col=uColor;
 if(uMap){vec4 tex=texture(uTex,uv);col.rgb*=pow(tex.rgb,vec3(2.2));col.a*=tex.a;}
 if(uMode==3){
   vec3 ground=pow(texture(uGround,wPos.xz/7.).rgb,vec3(2.2))*vec3(.64,.8,.44);
   float gravelGrain=texture(uTex,wPos.xz*.7).r-.5;
   col.rgb=mix(col.rgb,ground,smoothstep(.05,.90,edge+.35*gravelGrain));
 }
 if(col.a<.045) discard;
 vec3 n=normalize(wNormal),light=normalize(vec3(-.48,.86,.24));
 float diffuse=max(0.,dot(n,light));
 vec3 rgb=col.rgb*(vec3(.44,.51,.58)+diffuse*vec3(.86,.79,.64));
 if(uMode==1){ // paint catches the sun along the body curvature
   vec3 h=normalize(light+normalize(uEye-wPos)); rgb+=vec3(.40)*pow(max(0.,dot(n,h)),38.);
 } else if(uMode==2){rgb*=.93+.07*sin(dot(wPos.xz,vec2(.39,.68)));}
 float fog=smoothstep(65.,390.,length(uEye-wPos));
 rgb=mix(pow(max(rgb,vec3(0)),vec3(1./2.2)),vec3(.71,.78,.78),fog*.84);
 frag=vec4(rgb,col.a);
}`;
const treeVS = `#version 300 es
layout(location=0) in vec2 quad; layout(location=3) in vec4 tree; layout(location=4) in float angle;
uniform mat4 uVP; uniform vec3 uEye; uniform bool uShadow; out vec2 uv; out float dist; out float variation;
void main(){
 vec2 delta=uEye.xz-tree.xz; float len=max(.01,length(delta));
 vec2 right=vec2(delta.y,-delta.x)/len; float h=tree.w;
 vec3 p=tree.xyz;
 if(uShadow){p.xz+=right*quad.x*h*.55+vec2(.53,-.26)*quad.y*h;p.y+=.04;}
 else{p.xz+=right*quad.x*h*.52;p.y+=quad.y*h;}
 float slot=mod(floor((atan(delta.x,delta.y)+3.141593)*1.2732395+angle),8.);
 vec2 cell=vec2(slot,floor(mod(angle,3.)));
 uv=(cell+vec2(.012+.976*(quad.x+.5),.007+.986*(1.-quad.y)))/vec2(8.,3.);
 dist=len;variation=.92+.12*fract(angle*1.715);gl_Position=uVP*vec4(p,1);
}`;
const treeFS = `#version 300 es
precision highp float; in vec2 uv; in float dist; in float variation; uniform sampler2D uTex; uniform bool uShadow; out vec4 frag;
void main(){vec4 c=texture(uTex,uv);if(c.a<.32)discard;
 if(uShadow){frag=vec4(.08,.105,.08,.18*c.a);return;}
 float f=smoothstep(65.,390.,dist);frag=vec4(mix(c.rgb*variation,vec3(.71,.78,.78),f*.84),1);
}`;
const skyVS = `#version 300 es
out vec2 uv; void main(){vec2 xy=vec2((gl_VertexID<<1)&2,gl_VertexID&2);uv=xy;gl_Position=vec4(xy*2.-1.,1,1);}`;
const skyFS = `#version 300 es
precision mediump float; in vec2 uv;out vec4 frag;
void main(){float t=smoothstep(.24,1.,uv.y);frag=vec4(mix(vec3(.82,.85,.82),vec3(.43,.64,.84),t),1);}`;

function indexed(gl, pos, idx, uv = []) {
  const norms = new Float32Array(pos.length),
    a = new Float32Array(pos);
  for (let i = 0; i < idx.length; i += 3) {
    const [j, k, l] = idx.slice(i, i + 3).map((x) => x * 3);
    const n = cross(sub(a.slice(k, k + 3), a.slice(j, j + 3)), sub(a.slice(l, l + 3), a.slice(j, j + 3)));
    for (const q of [j, k, l]) for (let k = 0; k < 3; k++) norms[q + k] += n[k];
  }
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const buffers = [vertexData(gl, 0, 3, a), vertexData(gl, 1, 3, norms)];
  if (uv.length) buffers.push(vertexData(gl, 2, 2, uv));
  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buf);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(idx), gl.STATIC_DRAW);
  buffers.push(buf);
  return { vao, count: idx.length, buffers, indexType: gl.UNSIGNED_INT, offset: 0 };
}
function roadAndGround(gl, sim, stage) {
  const road = stage.road.filter((_, i) => i % 2 === 0 || i === stage.road.length - 1);
  const pos = [],
    uv = [],
    indices = [],
    roadPos = [],
    roadUV = [],
    roadEdge = [],
    roadIndices = [];
  const row = 14;
  let distance = 0;
  road.forEach(([x, y, z, w], i) => {
    const a = road[Math.max(0, i - 1)],
      b = road[Math.min(road.length - 1, i + 1)];
    const dx = b[0] - a[0],
      dz = b[2] - a[2],
      len = Math.hypot(dx, dz) || 1;
    if (i) distance += Math.hypot(x - a[0], z - a[2]);
    const right = [-dz / len, dx / len];
    for (const offset of [-270, -140, -78, -44, -23, -w - 4, -w, w, w + 4, 23, 44, 78, 140, 270]) {
      const px = x + right[0] * offset,
        pz = z + right[1] * offset;
      const py = sim.height(px, pz) - (Math.abs(offset) <= w ? 0.15 : 0);
      pos.push(px, py, pz);
      uv.push(px / 7, pz / 7);
    }
    for (const s of [-1.08, -0.87, 0, 0.87, 1.08]) {
      roadEdge.push(Math.abs(s) > 1 ? 1 : 0);
      const px = x + right[0] * s * w,
        pz = z + right[1] * s * w;
      roadPos.push(px, sim.height(px, pz) + 0.025, pz);
      roadUV.push((s * w) / 4, distance / 4);
    }
    if (i) {
      for (let j = 0; j < row - 1; j++) {
        const n = (i - 1) * row + j;
        indices.push(n, n + row, n + 1, n + 1, n + row, n + row + 1);
      }
      for (let j = 0; j < 4; j++) {
        let n = (i - 1) * 5 + j;
        roadIndices.push(n, n + 5, n + 1, n + 1, n + 5, n + 6);
      }
    }
  });
  // Cross-sections march from the left shoulder to the right. Keep upward normals.
  for (const [p, ix] of [
    [pos, indices],
    [roadPos, roadIndices],
  ]) {
    for (let k = 0; k < ix.length; k += 3) {
      const [a, b, c] = ix.slice(k, k + 3).map((v) => 3 * v);
      if ((p[b + 2] - p[a + 2]) * (p[c] - p[a]) - (p[b] - p[a]) * (p[c + 2] - p[a + 2]) < 0)
        [ix[k + 1], ix[k + 2]] = [ix[k + 2], ix[k + 1]];
    }
  }
  const ground = indexed(gl, pos, indices, uv),
    surface = indexed(gl, roadPos, roadIndices, roadUV);
  surface.buffers.push(vertexData(gl, 5, 1, roadEdge));
  return [ground, surface];
}
function rails(gl, barriers) {
  const pos = [],
    indices = [];
  const box = [
    [0, 2, 1, 0, 3, 2],
    [4, 5, 6, 4, 6, 7],
    [0, 1, 5, 0, 5, 4],
    [3, 7, 6, 3, 6, 2],
    [1, 2, 6, 1, 6, 5],
    [0, 4, 7, 0, 7, 3],
  ].flat();
  for (const {
    center: [x, y, z],
    half: [w, h, d],
    along,
  } of barriers) {
    const f = unit([along[0], 0, along[2]]),
      r = [f[2], 0, -f[0]],
      base = pos.length / 3;
    for (const dz of [-d, d])
      for (const [dx, dy] of [
        [-w, -h],
        [w, -h],
        [w, h],
        [-w, h],
      ])
        pos.push(x + r[0] * dx + f[0] * dz, y + dy, z + r[2] * dx + f[2] * dz);
    indices.push(...box.map((i) => i + base));
  }
  return indexed(gl, pos, indices);
}
function rocksMesh(gl, rocks) {
  const pos = [],
    indices = [];
  for (const [x, y, z, size, height, yaw] of rocks) {
    const start = pos.length / 3;
    pos.push(x, y + height * 0.82, z);
    for (let j = 0; j < 7; j++) {
      const a = yaw + (j * Math.PI * 2) / 7,
        r = size * (0.8 + 0.15 * Math.sin(2.7 * j + x));
      pos.push(x + r * Math.cos(a), y + 0.13 * height * (1 + Math.sin(2 * j + z)), z + r * Math.sin(a));
    }
    for (let j = 0; j < 7; j++) indices.push(start, start + 1 + ((j + 1) % 7), start + 1 + j);
  }
  return indexed(gl, pos, indices);
}
function forest(gl, trees) {
  const chunks = new Map(),
    sorted = [];
  for (const [x, y, z, height] of trees) {
    const ix = Math.floor(x / 70),
      iz = Math.floor(z / 70),
      k = ix + "," + iz;
    if (!chunks.has(k)) chunks.set(k, { x: (ix + 0.5) * 70, z: (iz + 0.5) * 70, trees: [] });
    chunks.get(k).trees.push(x, y, z, height, Math.abs(Math.sin(x * 0.037 + z * 0.123) * 37));
  }
  for (const c of chunks.values()) {
    c.start = sorted.length / 5;
    c.count = c.trees.length / 5;
    for (const v of c.trees) sorted.push(v);
    delete c.trees;
  }
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const quad = vertexData(gl, 0, 2, [-0.5, 0, 0.5, 0, -0.5, 1, -0.5, 1, 0.5, 0, 0.5, 1]);
  const instances = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, instances);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(sorted), gl.STATIC_DRAW);
  for (const loc of [3, 4]) {
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribDivisor(loc, 1);
  }
  return { vao, instances, chunks: [...chunks.values()], buffers: [quad, instances] };
}
function uniforms(gl, p, names) {
  return Object.fromEntries(names.split(" ").map((k) => [k, gl.getUniformLocation(p, k)]));
}
const colors = {
  white: [1, 1, 1, 1],
  floor: [0.64, 0.8, 0.44, 1],
  road: [1.04, 0.9, 0.75, 1],
  rail: [0.6, 0.62, 0.64, 1],
  shadow: [0.07, 0.09, 0.065, 0.52],
};
const wheelX = (q) => [Math.sin(q / 2), 0, 0, Math.cos(q / 2)],
  wheelY = (q) => [0, Math.sin(q / 2), 0, Math.cos(q / 2)];
const carNames = { asti: "asti_stradale", mv6: "mv6", toyama: "toyama_xr" };
export async function createRenderer(canvas) {
  const gl = canvas.getContext("webgl2", {
    alpha: false,
    antialias: true,
    powerPreference: "high-performance",
  });
  if (!gl) throw new Error("Sideways needs WebGL 2. Enable hardware acceleration and reload.");
  const mesh = program(gl, meshVS, meshFS),
    tree = program(gl, treeVS, treeFS),
    sky = program(gl, skyVS, skyFS);
  const m = uniforms(gl, mesh, "uVP uWorld uTex uGround uMap uMode uColor uEye"),
    t = uniforms(gl, tree, "uVP uEye uTex uShadow");
  const [roadTexture, groundTexture, treeTexture] = await Promise.all(
    [
      "textures/gravel_ground_01_albedo.jpg",
      "textures/forest_ground_04_albedo.jpg",
      "trees/impostor_albedo.png",
    ].map(async (p) => textureFromBlob(gl, await (await checkedFetch("./assets/" + p)).blob())),
  );
  const models = Object.fromEntries(
    await Promise.all(Object.entries(carNames).map(async ([k, v]) => [k, await loadCar(gl, v)])),
  );
  const white = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, white);
  gl.texImage2D(
    gl.TEXTURE_2D,
    0,
    gl.RGBA,
    1,
    1,
    0,
    gl.RGBA,
    gl.UNSIGNED_BYTE,
    new Uint8Array([255, 255, 255, 255]),
  );
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  const shape = [0, 0, 0],
    ix = [];
  for (let i = 0; i <= 18; i++) {
    const a = (i * 2 * Math.PI) / 18;
    shape.push(Math.sin(a), 0, Math.cos(a));
    if (i) ix.push(0, i, i + 1);
  }
  const shadow = indexed(gl, shape, ix);
  let land, road, guards, trees, rocks;
  function reset(sim, stage) {
    for (const o of [land, road, guards, trees, rocks])
      if (o) {
        for (const b of o.buffers) gl.deleteBuffer(b);
        gl.deleteVertexArray(o.vao);
      }
    [land, road] = roadAndGround(gl, sim, stage);
    guards = rails(gl, stage.barriers || []);
    rocks = rocksMesh(gl, stage.rocks || []);
    trees = forest(gl, stage.trees);
  }
  function drawPart(o, xf, color, tex, mode = 0) {
    gl.uniformMatrix4fv(m.uWorld, false, xf);
    gl.uniform4fv(m.uColor, color);
    gl.uniform1i(m.uMode, mode);
    gl.uniform1i(m.uMap, !!tex);
    gl.bindTexture(gl.TEXTURE_2D, tex || white);
    gl.bindVertexArray(o.vao);
    gl.drawElements(gl.TRIANGLES, o.count, o.indexType, o.offset);
  }
  function treesPass(vp, eye, forward, asShadow) {
    gl.useProgram(tree);
    gl.uniformMatrix4fv(t.uVP, false, vp);
    gl.uniform3fv(t.uEye, eye);
    gl.uniform1i(t.uShadow, asShadow);
    gl.bindTexture(gl.TEXTURE_2D, treeTexture);
    gl.bindVertexArray(trees.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, trees.instances);
    for (const c of trees.chunks) {
      const dx = c.x - eye[0],
        dz = c.z - eye[2];
      if (dx * dx + dz * dz > (asShadow ? 145 : 405) ** 2 || dx * forward[0] + dz * forward[2] < -75)
        continue;
      gl.vertexAttribPointer(3, 4, gl.FLOAT, false, 20, c.start * 20);
      gl.vertexAttribPointer(4, 1, gl.FLOAT, false, 20, c.start * 20 + 16);
      gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, c.count);
    }
  }
  function draw(sim, cars, seat, count, rect, paintSeats) {
    const car = cars[seat],
      model = transform(car.pos, car.rot);
    const fwd = unit([-model[8], 0, -model[10]]);
    const eye = add(car.pos, add(scale(fwd, -6.8), [0, 3.0, 0]));
    eye[1] = Math.max(eye[1], sim.height(eye[0], eye[2]) + 1.1);
    const focus = add(car.pos, add(scale(fwd, 2.7), [0, 0.88, 0]));
    const vp = viewProjection(eye, focus, rect[2] / rect[3]);
    gl.viewport(...rect);
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(...rect);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(sky);
    gl.bindVertexArray(null);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    gl.useProgram(mesh);
    gl.uniformMatrix4fv(m.uVP, false, vp);
    gl.uniform3fv(m.uEye, eye);
    drawPart(land, identity(), colors.floor, groundTexture, 2);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, groundTexture);
    gl.uniform1i(m.uGround, 1);
    gl.activeTexture(gl.TEXTURE0);
    drawPart(road, identity(), colors.road, roadTexture, 3);
    if (guards.count) drawPart(guards, identity(), colors.rail);
    if (rocks.count) drawPart(rocks, identity(), [0.26, 0.29, 0.22, 1]);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    treesPass(vp, eye, fwd, true);
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    treesPass(vp, eye, fwd, false);
    gl.useProgram(mesh);
    gl.uniformMatrix4fv(m.uVP, false, vp);
    gl.uniform3fv(m.uEye, eye);
    cars.forEach((c, i) => {
      const world = transform(c.pos, c.rot),
        pieces = models[c.model] || models.asti;
      const base = sim.height(c.pos[0], c.pos[2]);
      gl.enable(gl.BLEND);
      gl.depthMask(false);
      const yaw = Math.atan2(world[8], world[10]);
      drawPart(
        shadow,
        transform([c.pos[0], base + 0.065, c.pos[2]], wheelY(yaw), [1.12, 1, 2.2]),
        colors.shadow,
      );
      gl.disable(gl.BLEND);
      gl.depthMask(true);
      for (const part of pieces) {
        let local = multiply(transform([0, c.ride || 0, 0]), part.local);
        if (part.wheel >= 0 && c.wheels[part.wheel]) {
          const w = c.wheels[part.wheel];
          local = transform(w.center, wheelY(w.steer));
          if (part.roll) local = multiply(local, transform([0, 0, 0], wheelX(-w.spin)));
        }
        if (part.alpha) {
          gl.enable(gl.BLEND);
          gl.depthMask(false);
        }
        const color = part.paint ? paint[(i < paintSeats ? i : i + 3) % paint.length] : part.color;
        drawPart(part, multiply(world, local), color, part.texture, part.paint ? 1 : 0);
      }
      gl.disable(gl.BLEND);
      gl.depthMask(true);
    });
  }
  return { reset, draw };
}
