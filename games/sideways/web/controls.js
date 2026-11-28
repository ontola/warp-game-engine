const keys = new Set(),
  touch = new Set(),
  buttonsDown = [],
  slotPads = [],
  hostFrames = new Map();
const channel = "splitscreen-club-webgame-v1",
  heldCodes = ["Space", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Enter"];
const dead = (v) => (Math.abs(v) < 0.1 ? 0 : v);
const normalize = (v) => Math.max(-1, Math.min(1, (v || 0) / 32767));
export const defaultInput = () => ({ gas: 0, brake: 0, steer: 0, hand: 0, recover: false });
export function clearInputs() {
  keys.clear();
  touch.clear();
  hostFrames.clear();
  buttonsDown.length = 0;
}
export function attachInput(onPause, activate) {
  window.addEventListener("keydown", (e) => {
    if (["SELECT", "BUTTON"].includes(e.target.tagName) && !document.getElementById("overlay").hidden) return;
    if (heldCodes.includes(e.code)) e.preventDefault();
    if (e.code === "Escape" && !e.repeat) onPause();
    keys.add(e.code);
  });
  window.addEventListener("keyup", (e) => {
    keys.delete(e.code);
  });
  window.addEventListener("blur", clearInputs);
  for (const b of document.querySelectorAll("[data-control]")) {
    b.addEventListener("pointerdown", (e) => {
      b.setPointerCapture(e.pointerId);
      touch.add(b.dataset.control);
      activate();
      e.preventDefault();
    });
    for (const event of ["pointerup", "pointercancel", "lostpointercapture"])
      b.addEventListener(event, () => touch.delete(b.dataset.control));
  }
}
export function hostInput(frames) {
  hostFrames.clear();
  for (const f of frames) hostFrames.set(f.controller, f);
}
export function resetSeats() {
  slotPads.length = 0;
}
export function input(seat, tokens, seats) {
  const i = defaultInput();
  if (tokens) {
    const f = hostFrames.get(tokens[seat]);
    if (f) {
      const a = f.axes || [],
        b = f.buttons || 0;
      i.gas = Math.max(0, normalize(a[5]));
      i.brake = Math.max(0, normalize(a[4]));
      i.steer = dead(normalize(a[0]));
      i.hand = Number(!!(b & 1));
      i.recover = !!(b & 4);
    }
  } else {
    const pads = Array.from(navigator.getGamepads?.() || []).filter(Boolean);
    // Keep connected pads in their seats as the device count changes. Leave
    // seat one for the keyboard when there are fewer pads than drivers.
    for (let n = 0; n < seats; n++) {
      const old = slotPads[n];
      if (old && !pads.some((p) => p.index === old.index && p.id === old.id)) old.connected = false;
    }
    for (const p of pads) {
      if (slotPads.some((s) => s?.connected && s.index === p.index && s.id === p.id)) continue;
      const start = pads.length < seats ? 1 : 0;
      let n = slotPads.findIndex((s) => s && !s.connected && s.id === p.id && s.index === p.index);
      if (n < 0) n = slotPads.findIndex((s) => s && !s.connected && s.id === p.id);
      if (n < 0)
        for (let j = start; j < seats; j++) {
          if (!slotPads[j]?.connected) {
            n = j;
            break;
          }
        }
      if (n >= 0) slotPads[n] = { id: p.id, index: p.index, connected: true };
    }
    const assigned = slotPads[seat];
    const p = assigned?.connected ? pads.find((p) => p.index === assigned.index) : null;
    if (p) {
      i.gas = p.buttons[7]?.value || 0;
      i.brake = p.buttons[6]?.value || 0;
      i.steer = dead(p.axes[0] || 0);
      i.hand = Number(!!p.buttons[0]?.pressed);
      i.recover = !!p.buttons[2]?.pressed;
    }
  }
  // The room owns keyboard-to-seat routing. Split keyboards use its virtual axes
  // exclusively; a single keyboard may also use the game's native WASD bindings.
  const isRoomKeyboard = tokens?.[seat]?.includes("keyboard");
  const rawKeys = tokens
    ? isRoomKeyboard && tokens.filter((t) => t.includes("keyboard")).length === 1
    : seat === 0;
  if (isRoomKeyboard) {
    const y = normalize(hostFrames.get(tokens[seat])?.axes?.[1]);
    i.gas = Math.max(i.gas, -y);
    i.brake = Math.max(i.brake, y);
  }
  if (rawKeys) {
    i.gas = Math.max(i.gas, Number(keys.has("KeyW") || keys.has("ArrowUp")));
    i.brake = Math.max(i.brake, Number(keys.has("KeyS") || keys.has("ArrowDown")));
    const turn =
      Number(keys.has("KeyD") || keys.has("ArrowRight")) - Number(keys.has("KeyA") || keys.has("ArrowLeft"));
    if (turn) i.steer = turn;
    i.hand = Math.max(i.hand, Number(keys.has("Space")));
    i.recover ||= keys.has("KeyR");
  }
  if (seat === 0) {
    i.gas = Math.max(i.gas, Number(touch.has("gas")));
    i.brake = Math.max(i.brake, Number(touch.has("brake")));
    i.hand = Math.max(i.hand, Number(touch.has("hand")));
    const steer = Number(touch.has("right")) - Number(touch.has("left"));
    if (steer) i.steer = steer;
    i.recover ||= touch.has("recover");
  }
  const held = i.recover;
  i.recover = held && !buttonsDown[seat];
  buttonsDown[seat] = held;
  return i;
}
export function hostBridge(handle) {
  if (window.parent === window) return null;
  const send = (payload) => window.parent.postMessage({ channel, payload }, location.origin);
  window.addEventListener("message", (e) => {
    if (e.origin === location.origin && e.source === parent && e.data?.channel === channel && e.data.payload)
      handle(e.data.payload, send);
  });
  return send;
}
