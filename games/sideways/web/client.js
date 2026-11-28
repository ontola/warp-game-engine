import init, { Rally } from "./pkg/sideways_web.js";
import { createRenderer } from "./renderer.js";
import { interpolate } from "./math.js";
import { attachInput, input, resetSeats, clearInputs, hostBridge, hostInput } from "./controls.js";
import { Engines } from "./audio.js";

const $ = (id) => document.getElementById(id),
  canvas = $("course"),
  engine = new Engines();
const query = new URLSearchParams(location.search);
const validSeats = (n) => Math.min(4, Math.max(1, Math.trunc(Number(n) || 1)));
const seed = Number(query.get("seed") || 1) >>> 0;
let graphics,
  sim,
  stage,
  prev,
  now,
  seats = 1,
  active = false,
  ready = false,
  managed = false,
  tokens = null,
  session = null,
  prepared = null,
  sendHost;
let last = 0,
  accum = 0,
  huds = [],
  seatRects = [],
  lastInputs = [];
const tickLength = 1 / 120;
window.sideways = { state: () => now, seats: () => seats };
function clock(n) {
  n = Math.max(0, n);
  return (
    Math.floor(n / 60) +
    ":" +
    String(Math.floor(n) % 60).padStart(2, "0") +
    "." +
    String(Math.floor(n * 10) % 10)
  );
}
function changeStatus(text) {
  $("status").textContent = text;
}
function viewRects(count) {
  if (count === 1) return [[0, 0, 1, 1]];
  if (count === 2)
    return [
      [0, 0, 1, 0.5],
      [0, 0.5, 1, 0.5],
    ];
  return [
    [0, 0, 0.5, 0.5],
    [0.5, 0, 0.5, 0.5],
    [0, 0.5, 0.5, 0.5],
    [0.5, 0.5, 0.5, 0.5],
  ].slice(0, count);
}
function makeHuds() {
  const frag = document.createDocumentFragment();
  huds = [];
  seatRects = viewRects(seats);
  seatRects.forEach(([x, y, w, h], i) => {
    const box = document.createElement("div");
    box.className = "driver";
    box.dataset.seat = i + 1;
    Object.assign(box.style, {
      left: x * 100 + "%",
      top: y * 100 + "%",
      width: w * 100 + "%",
      height: h * 100 + "%",
    });
    box.style.setProperty("--paint", ["#e4574e", "#4898eb", "#edbc49", "#61b87b"][i]);
    box.innerHTML =
      '<div class="tag"><b></b><small></small></div><div class="pace"></div><div class="dash"><b></b><small></small></div><div class="count"></div>';
    huds.push({
      time: box.querySelector(".tag b"),
      rank: box.querySelector(".tag small"),
      note: box.querySelector(".pace"),
      speed: box.querySelector(".dash b"),
      gear: box.querySelector(".dash small"),
      count: box.querySelector(".count"),
    });
    frag.append(box);
  });
  $("instruments").replaceChildren(frag);
}
function setText(node, s) {
  if (node.textContent !== s) node.textContent = s;
}
function updateHud() {
  const order = now.cars
    .map((_, i) => i)
    .sort(
      (a, b) =>
        Number(now.cars[b].finished) - Number(now.cars[a].finished) ||
        (now.cars[a].finished ? now.cars[a].time - now.cars[b].time : now.cars[b].along - now.cars[a].along),
    );
  for (let i = 0; i < seats; i++) {
    const h = huds[i],
      c = now.cars[i];
    if (!c) continue;
    setText(h.time, clock(c.finished ? c.time : now.clock));
    setText(h.rank, "P" + (i + 1) + " · " + (order.indexOf(i) + 1) + "/" + order.length);
    setText(h.speed, Math.round(c.speed) + " km/h");
    setText(h.gear, "Gear " + (c.gear < 0 ? "R" : c.gear || "N"));
    const note = stage.notes.find((n) => n.along > c.along + 3 && n.along < c.along + 135);
    setText(h.note, note ? note.label.toUpperCase() + " · " + Math.round(note.along - c.along) + " m" : "");
    setText(
      h.count,
      c.finished
        ? "Finished · " + clock(c.time)
        : now.clock < 0
          ? String(Math.ceil(-now.clock))
          : now.clock < 1
            ? "GO"
            : "",
    );
  }
}
function showRace() {
  active = true;
  last = 0;
  accum = 0;
  clearInputs();
  $("overlay").hidden = true;
  $("actions").hidden = managed;
  $("touch").hidden = !matchMedia("(pointer: coarse)").matches;
  if (!managed) canvas.focus();
}
function hold() {
  active = false;
  clearInputs();
  last = 0;
  accum = 0;
  engine.reset();
  $("touch").hidden = true;
}
function pause() {
  if (!sim) return;
  if (managed) {
    sendHost?.({ type: "request_overlay", session });
    return;
  }
  if (!active) {
    showRace();
    return;
  }
  hold();
  $("overlay").hidden = false;
  $("actions").hidden = true;
  $("setup").hidden = true;
  $("paused").hidden = false;
  changeStatus("Stage paused.");
  $("continue").focus();
}
function newRace(number) {
  hold();
  sim?.free();
  seats = validSeats(number);
  resetSeats();
  sim = new Rally(seed, seats);
  stage = JSON.parse(sim.stage());
  graphics.reset(sim, stage);
  now = JSON.parse(sim.state());
  prev = now;
  makeHuds();
  updateHud();
}
function stageChanged() {
  stage = JSON.parse(sim.stage());
  graphics.reset(sim, stage);
  prev = now;
}
function render(ts) {
  if (!sim || !active) {
    last = 0;
    requestAnimationFrame(render);
    return;
  }
  const elapsed = last ? Math.max(0, Math.min(0.1, (ts - last) / 1000)) : 0;
  last = ts;
  accum += elapsed;
  // Poll once per actual tick so one-shot recovery is preserved at high refresh rates.
  while (accum + 1e-9 >= tickLength) {
    for (let i = 0; i < seats; i++) {
      const c = (lastInputs[i] = input(i, tokens, seats));
      sim.input(i, c.gas, c.brake, c.steer, c.hand, c.recover);
    }
    const oldRound = now.round;
    sim.step();
    prev = now;
    now = JSON.parse(sim.state());
    if (now.round !== oldRound) stageChanged();
    accum -= tickLength;
  }
  const dpr = Math.min(devicePixelRatio || 1, 1.5, Math.max(0.5, 1600 / Math.max(1, innerWidth)));
  const w = Math.max(2, Math.round(canvas.clientWidth * dpr)),
    h = Math.max(2, Math.round(canvas.clientHeight * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const cars = now.cars.map((c, i) =>
    interpolate(prev.cars[i] || c, c, Math.max(0, Math.min(1, accum / tickLength))),
  );
  for (let i = 0; i < seats; i++) {
    const [x, y, dx, dy] = seatRects[i];
    const l = Math.round(w * x),
      b = h - Math.round(h * (y + dy));
    graphics.draw(
      sim,
      cars,
      i,
      seats,
      [l, b, Math.round(w * (x + dx)) - l, h - Math.round(h * y) - b],
      seats,
    );
  }
  updateHud();
  engine.update(cars, lastInputs, seats);
  requestAnimationFrame(render);
}
function safeStart(count) {
  try {
    newRace(count);
    showRace();
  } catch (e) {
    report(e);
  }
}
function report(e) {
  hold();
  $("overlay").hidden = false;
  $("setup").hidden = true;
  $("paused").hidden = true;
  $("actions").hidden = true;
  changeStatus(e?.message || String(e));
  console.error("Sideways", e);
}
async function prepareHost() {
  if (!ready || !prepared) return;
  const msg = prepared;
  prepared = null;
  session = msg.session;
  managed = true;
  tokens = (msg.seats || []).slice(0, 4).map((s, i) => s.controller || "web:seat:" + i);
  try {
    newRace(tokens.length || 1);
    changeStatus("Ready on the starting grid.");
    sendHost({ type: "ready", session });
  } catch (e) {
    report(e);
    sendHost({ type: "error", session, message: String(e) });
  }
}
sendHost = hostBridge((msg) => {
  if (msg.type === "prepare" && msg.game === "sideways") {
    prepared = msg;
    prepareHost();
    return;
  }
  if (msg.session !== session || !session) return;
  if (msg.type === "start" || msg.type === "resume") showRace();
  if (msg.type === "pause") hold();
  if (msg.type === "controller_frame") hostInput(msg.controllers || []);
  if (msg.type === "dispose") {
    hold();
    engine.reset();
    sim?.free();
    sim = null;
    session = null;
    tokens = null;
    prepared = null;
  }
});
attachInput(pause, () => engine.unlock());
document.addEventListener("pointerdown", () => engine.unlock(), { once: true });
document.addEventListener("keydown", () => engine.unlock(), { once: true });
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    last = 0;
    accum = 0;
    clearInputs();
    engine.reset();
  }
});
$("seats").value = String(validSeats(query.get("players") || query.get("seats")));
$("start").onclick = () => {
  engine.unlock();
  safeStart($("seats").value);
};
$("restart").onclick = () => safeStart(seats);
$("continue").onclick = showRace;
$("pause").onclick = pause;
$("audio").onclick = () => {
  engine.unlock();
  engine.mute(!engine.muted);
  $("audio").setAttribute("aria-pressed", String(engine.muted));
  $("audio").textContent = engine.muted ? "Muted" : "Sound";
};
canvas.tabIndex = -1;
canvas.addEventListener("webglcontextlost", (e) => {
  e.preventDefault();
  report(new Error("The graphics context was interrupted. Reload Sideways to restart."));
});
if (sendHost) sendHost({ type: "hello", role: "game", game: "sideways", protocol_version: 1 });
try {
  const [, r] = await Promise.all([init(), createRenderer(canvas)]);
  graphics = r;
  ready = true;
  $("setup").hidden = !!sendHost;
  changeStatus(sendHost ? "Joining the room…" : "One gravel stage. Race the pack to the finish.");
  if (prepared) await prepareHost();
  else if (!sendHost && query.get("autostart") === "1") safeStart($("seats").value);
  requestAnimationFrame(render);
} catch (e) {
  report(e);
}
