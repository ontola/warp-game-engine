const channel = "splitscreen-club-webgame-v1";
let current;

function send(payload) {
    current?.frame.contentWindow?.postMessage({channel, payload}, location.origin);
}

function closeGame() {
    if (!current) return;
    send({type:"dispose", session:current.prepare.session});
    current.layer.remove();
    current = undefined;
}

export async function catalogJSON() {
    return JSON.stringify(await window.clubGameLibrary());
}

// The layer on screen, or (ahead) laid out and running but invisible under
// the room's canvas, so the game loads and draws its warm-up unseen.
const SHOWN = "position:fixed;inset:0;z-index:90;background:#12151c";
const AHEAD = "position:fixed;inset:0;z-index:-1;opacity:0;pointer-events:none";

// Open the game up next hidden (main.rs fetch_ahead): it gets welcome and
// prepare now, start only when Play shows it (mount). True when opened.
export function preload(entry, title, description) {
    const {players} = JSON.parse(description);
    if (current && (current.ahead || !current.layer.hidden)) {
        if (!current.ahead || (current.entry === entry && current.players === players)) return false;
    } else if (current) return false;
    open(entry, title, description, true);
    return true;
}

// Whether `entry` for `players` is open ahead (Play shows it without a load).
export function openedAhead(entry, players) {
    return !!current?.ahead && current.entry === entry && current.players === players;
}

// Whether `entry` for `players`, opened ahead, said it is ready.
export function readyAhead(entry, players) {
    return openedAhead(entry, players) && current.ready;
}

// Another game starts: the one opened ahead goes (it would share the GPU).
export function dropAhead() {
    if (current?.ahead) closeGame();
}

// Show `entry` for Play: the game opened ahead when it is that one for as
// many players (its session goes back to the engine), else a fresh one.
// Either way it stays unseen, the room's loading card on screen, until it
// says it is ready and has drawn after start (Joep, 3 December 2026: Ball
// Kickers went full screen before it had loaded).
export function mount(entry, title, description) {
    const {players} = JSON.parse(description);
    if (current?.ahead && current.entry === entry && current.players === players) {
        current.ahead = false;
        if (current.ready) start();
        return current.prepare.session;
    }
    open(entry, title, description, false);
    return current.prepare.session;
}

// Start the game Play opened and show it once it has drawn a frame or two.
function start() {
    const c = current;
    send({type:"start", session:c.prepare.session});
    afterFrames(c, 2, () => reveal(c));
}

// Run `then` after `n` of the game's own frames (or half a second).
function afterFrames(c, n, then) {
    let done = false;
    const finish = () => { if (!done) { done = true; then(); } };
    setTimeout(finish, 500);
    try {
        const w = c.frame.contentWindow;
        const step = k => k <= 0 ? finish() : w.requestAnimationFrame(() => step(k - 1));
        step(n);
    } catch { finish(); }
}

function reveal(c) {
    if (current !== c || c.ahead || c.shown) return;
    c.shown = true;
    c.layer.style.cssText = SHOWN;
    c.back.hidden = false;
    if (!c.layer.hidden) c.frame.focus();
}

// Whether the game Play opened is on screen (the room's card can go).
export function shown(session) {
    return current?.prepare.session === session && !!current.shown;
}

function open(entry, title, description, ahead) {
    closeGame();
    const url = new URL(entry, document.baseURI);
    if (url.origin !== location.origin || !["http:", "https:"].includes(url.protocol))
        throw new Error("HTML games must be served from the lobby origin");
    const {party, prepare, players} = JSON.parse(description);
    const layer = document.createElement("div");
    layer.id = "html-game";
    // Unseen until ready (mount, reveal).
    layer.style.cssText = AHEAD;
    const frame = document.createElement("iframe");
    frame.title = title;
    frame.allow = "autoplay; fullscreen; gamepad";
    frame.style.cssText = "width:100%;height:100%;border:0;display:block";
    const back = document.createElement("button");
    back.type = "button";
    back.textContent = "Back to room";
    back.style.cssText = "position:absolute;top:8px;right:8px;padding:6px 10px;background:#18212c;color:white;border:1px solid #89909a;border-radius:4px;cursor:pointer";
    back.onclick = () => window.warp.back_to_room();
    frame.addEventListener("load", () => {
        if (current?.frame !== frame) return;
        try {
            // Keyboard events inside an iframe do not reach Warp's device router.
            for (const type of ["keydown", "keyup"])
                frame.contentWindow.addEventListener(type, e => {
                    if (!current?.managed || current.layer.hidden || current.ahead) return;
                    const canvas = document.querySelector("#warp");
                    canvas?.dispatchEvent(new KeyboardEvent(type, {key:e.key,code:e.code,
                        repeat:e.repeat,ctrlKey:e.ctrlKey,altKey:e.altKey,shiftKey:e.shiftKey,
                        metaKey:e.metaKey,bubbles:true,cancelable:true}));
                }, true);
        } catch { /* A navigation away from the lobby origin ends input forwarding. */ }
    });
    back.hidden = true;
    const c = current = {layer, frame, back, prepare, party, entry, players, ahead, managed:false, ready:false, shown:false};
    frame.src = url.href;
    layer.append(frame, back);
    document.body.append(layer);
    // A page that never speaks the club's protocol shows once it has
    // loaded and had time to draw.
    frame.addEventListener("load", () => setTimeout(() => { if (!c.managed && !c.ahead) reveal(c); }, 3000));
}

if (typeof window !== "undefined") window.addEventListener("message", e => {
    if (!current || e.origin !== location.origin || e.source !== current.frame.contentWindow ||
        e.data?.channel !== channel) return;
    const msg = e.data.payload;
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "hello" && msg.role === "game" && msg.game === current.prepare.game) {
        current.managed = true;
        current.ready = false;
        send({type:"welcome", protocol_version:1, party:current.party});
        send(current.prepare);
    } else if (current.managed && msg.session === current.prepare.session) {
        if (msg.type === "ready" && !current.ready) {
            current.ready = true;
            // Opened ahead: start waits for Play (mount).
            if (current.ahead) return;
            start();
            if (current.layer.hidden) send({type:"pause", session:msg.session});
        } else if (msg.type === "request_overlay" && current.shown && !current.layer.hidden && !current.ahead) {
            window.warp.back_to_room();
        }
    } else if (current.managed && msg.type === "request_overlay" && msg.session == null && current.shown && !current.layer.hidden && !current.ahead) {
        // The v1 SDK's overlay request may omit the session on its dedicated channel.
        window.warp.back_to_room();
    }
});

export function active(session) {
    return current?.prepare.session === session && current.ready && current.shown && !current.pausing && !current.layer.hidden && !current.ahead;
}
export function input(session, frames) {
    if (active(session)) send({type:"controller_frame", session, controllers:JSON.parse(frames)});
}
export function pause() {
    if (!current || current.layer.hidden || current.ahead) return true;
    if (!current.managed || !current.shown) { closeGame(); return false; }
    const c = current;
    c.pausing = true;
    // Its picture for the room's TV (takeShot), grabbed in the game's next
    // frame right after it drew, before it pauses and hides.
    c.shot = new Promise(ok => afterFrames(c, 1, () => { ok(grab(c)); hide(c); }));
    document.querySelector("#warp")?.focus();
    return true;
}

function hide(c) {
    if (current !== c || !c.pausing) return;
    c.pausing = false;
    send({type:"pause", session:c.prepare.session});
    c.layer.hidden = true;
}

// The game's biggest canvas, copied to at most 640 wide (null without one).
function grab(c) {
    try {
        const canvases = [...c.frame.contentDocument.querySelectorAll("canvas")];
        const src = canvases.sort((a, b) => b.width * b.height - a.width * a.height)[0];
        if (!src || !src.width || !src.height) return null;
        const w = Math.min(640, src.width), h = Math.max(1, Math.round(w * src.height / src.width));
        const out = document.createElement("canvas");
        out.width = w; out.height = h;
        out.getContext("2d").drawImage(src, 0, 0, w, h);
        return out;
    } catch { return null; }
}

// PNG bytes of the frame the game showed when it was left (pause), or null.
export async function takeShot() {
    const p = current?.shot;
    if (!p) return null;
    current.shot = undefined;
    const canvas = await p;
    if (!canvas) return null;
    const blob = await new Promise(ok => canvas.toBlob(ok, "image/png"));
    return blob ? new Uint8Array(await blob.arrayBuffer()) : null;
}
export function resume(session) {
    if (current?.prepare.session !== session) return false;
    current.shot = undefined;
    current.pausing = false;
    current.layer.hidden = false;
    current.frame.focus();
    if (current.ready) send({type:"resume",session});
    return true;
}
export function dispose(session) {
    if (current?.prepare.session === session) closeGame();
}
