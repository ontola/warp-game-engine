// The Game Room's pad: a small stick, jump and whatever works where your
// character stands. It sends its whole state ({b, x, y}, a pad's buttons and
// stick) and the room answers what the buttons do now.
(function () {
  const BIT = { jump: 1, grab: 2, x: 4, y: 8, lb: 16, rb: 32, menu: 128, use: 1 << 20 };
  const $ = (id) => document.getElementById(id);
  const pad = { b: 0, x: 0, y: 0 };
  let sent = "", last = 0, timer = 0;

  const room = GameNight.connect(show, (status) => {
    if (status === "connected") { sent = ""; push(); }
    else $("line").textContent = "Reconnecting…";
  });

  function push() {
    timer = 0;
    const text = JSON.stringify(pad);
    if (text === sent) return;
    sent = text;
    last = performance.now();
    room.send(pad);
  }
  // Buttons go out at once, the stick at most 25 times a second.
  function changed(now) {
    if (now) { clearTimeout(timer); push(); }
    else if (!timer) timer = setTimeout(push, Math.max(0, 40 - (performance.now() - last)));
  }

  function show(s) {
    if (!s || s.type !== "room") return;
    document.documentElement.style.setProperty("--me", s.color || "#7c5cff");
    $("line").textContent = s.line || "";
    label("y", s.y);
    label("x", s.x);
    $("lb").hidden = $("rb").hidden = !s.turn;
    label("use", s.use);
    $("menu").textContent = s.menu ? "Close" : "Menu";
    $("jump").textContent = s.a || "Jump";
    $("grab").textContent = s.b || "Grab";
    $("pad").classList.toggle("menu", !!s.menu);
  }
  function label(id, text) { $(id).hidden = !text; if (text) $(id).textContent = text; else release(id); }

  const holding = {};
  function release(id) {
    delete holding[id];
    $(id).classList.remove("down");
    if (pad.b & BIT[id]) { pad.b &= ~BIT[id]; changed(true); }
  }
  for (const id of Object.keys(BIT)) {
    const el = $(id);
    el.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      try { el.setPointerCapture(e.pointerId); } catch (_) { /* already gone */ }
      holding[id] = e.pointerId;
      el.classList.add("down");
      if (navigator.vibrate) navigator.vibrate(8);
      pad.b |= BIT[id];
      changed(true);
    });
    for (const end of ["pointerup", "pointercancel", "lostpointercapture"]) el.addEventListener(end, (e) => { if (holding[id] === e.pointerId) release(id); });
  }

  // The stick starts where the thumb lands, so nobody has to look for it.
  const stick = $("stick"), knob = $("knob"), ring = $("ring");
  let thumb = null, from = [0, 0];
  const REACH = 46;
  function place(cx, cy, dx, dy) {
    ring.style.left = cx + "px"; ring.style.top = cy + "px";
    knob.style.left = cx + dx + "px"; knob.style.top = cy + dy + "px";
  }
  function rest() {
    thumb = null; pad.x = 0; pad.y = 0;
    for (const el of [ring, knob]) { el.style.left = ""; el.style.top = ""; }
    changed(true);
  }
  stick.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    if (thumb !== null) return;
    try { stick.setPointerCapture(e.pointerId); } catch (_) { /* already gone */ }
    thumb = e.pointerId;
    const r = stick.getBoundingClientRect();
    from = [e.clientX - r.left, e.clientY - r.top];
    place(from[0], from[1], 0, 0);
  });
  stick.addEventListener("pointermove", (e) => {
    if (e.pointerId !== thumb) return;
    const r = stick.getBoundingClientRect();
    let dx = e.clientX - r.left - from[0], dy = e.clientY - r.top - from[1];
    const far = Math.hypot(dx, dy), k = far > REACH ? REACH / far : 1;
    dx *= k; dy *= k;
    place(from[0], from[1], dx, dy);
    const round = (v) => Math.round((v / REACH) * 20) / 20;
    if (pad.x !== round(dx) || pad.y !== round(dy)) { pad.x = round(dx); pad.y = round(dy); changed(false); }
  });
  for (const end of ["pointerup", "pointercancel", "lostpointercapture"]) stick.addEventListener(end, (e) => { if (e.pointerId === thumb) rest(); });

  function letGo() {
    for (const id of Object.keys(holding)) release(id);
    pad.b = 0;
    rest();
  }
  addEventListener("blur", letGo);
  document.addEventListener("visibilitychange", () => { if (document.hidden) letGo(); });
  addEventListener("contextmenu", (e) => e.preventDefault());
})();
