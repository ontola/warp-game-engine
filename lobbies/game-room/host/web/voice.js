// Voice between online couches (Joep, 29 November 2026: "omegle for
// gaming", just join and talk). One microphone per couch: this page's.
//
// The host page relays: every couch that follows this room (?follow=CODE)
// keeps one WebRTC connection with the host, signalled in the cloud's room
// `voice-CODE` (gamenight-cloud signal.rs, the same socket as the games'
// `club-CODE`), and the host sends each couch the voices of all the others
// on that connection. So it takes no cloud change and works wherever the
// game link works (TURN from /v1/ice). Nothing is recorded or stored.
//
// The browser asks for the microphone only once another couch is really
// connected. The mic is open (push-to-talk does not go with a controller in
// your hands); mute with a click on the chip, or hold Back and press X.
// While someone else talks the game plays softer (window.warpDuck, the
// AUDIO_UNLOCK script in engine/tools/build-web.py).
//
// ?voice=off (or ?online=off) leaves it out. window.splitscreenVoice:
// active(), muted(), toggle(); the engine calls toggle() on Back + X.
(() => {
  const q = new URLSearchParams(location.search);
  if (q.get('voice') === 'off' || q.get('online') === 'off' || q.get('cloud') === 'off' || !window.RTCPeerConnection || !navigator.mediaDevices) return;
  const log = m => { try { window.warp?.log?.('voice: ' + m); } catch (e) {} console.info('voice: ' + m); };
  // The signaling server: ?signal= (ws://, wss://, http://, https:// or a
  // bare host, which gets wss://) or this page's origin. Anything else
  // falls back to the origin, so the socket URL is always ws:// or wss://.
  const signalBase = () => {
    const raw = (q.get('signal') || '').trim();
    for (const s of raw ? [/^[a-z][a-z0-9+.-]*:\/\//i.test(raw) ? raw : 'wss://' + raw, location.origin] : [location.origin]) {
      try {
        const u = new URL(s);
        const ws = { 'http:': 'ws:', 'https:': 'wss:', 'ws:': 'ws:', 'wss:': 'wss:' }[u.protocol];
        if (ws && u.host) return { ws: ws + '//' + u.host + u.pathname.replace(/\/+$/, ''), http: (ws === 'wss:' ? 'https:' : 'http:') + '//' + u.host + u.pathname.replace(/\/+$/, '') };
      } catch (e) {}
      if (raw && s !== location.origin) log('ignoring ?signal=: not a ws(s) or http(s) address');
    }
    return null;
  };
  const base = signalBase();
  if (!base) { log('off: no signaling address for this page (' + location.protocol + ')'); return; }
  const httpBase = base.http, wsBase = base.ws;
  const follow = q.get('follow');
  // A socket to the signaling server, or null when the browser refuses
  // the address (SPLITSCREEN-BROWSER-HOST-1X: Chrome said "the provided URL
  // is invalid" for a wss:// address, which native Chrome never words
  // that way). Logs and reports the scheme and whether WebSocket is the
  // browser's own, so the next report says which it was; voice stays off
  // and the caller tries again later.
  const socket = path => {
    const url = wsBase + path;
    try { return new WebSocket(url); } catch (e) {
      const scheme = (/^([a-z][a-z0-9+.-]*):/i.exec(url) || [])[1] || 'none';
      let native = 'unknown';
      try { native = /\[native code\]/.test(Function.prototype.toString.call(window.WebSocket)) ? 'native' : 'replaced'; } catch (err) {}
      const what = `socket refused: scheme ${scheme}, ${native} WebSocket, ?signal ${q.has('signal') ? 'set' : 'unset'}: ${e?.name || 'Error'}: ${e?.message || e}`;
      log(what);
      window.splitscreenReport?.('voice-socket', what, e?.stack, 'warning');
      return null;
    }
  };

  // ---- ICE (the cloud's STUN and TURN, as the games use) ----
  let ice = null;
  const iceServers = async () => {
    if (ice) return ice;
    try { const r = await fetch(httpBase + '/v1/ice', { credentials: 'omit' }); ice = (await r.json()).iceServers; } catch (e) {}
    if (!Array.isArray(ice)) ice = [{ urls: ['stun:stun.cloudflare.com:3478'] }];
    return ice;
  };

  // ---- the microphone ----
  let mic = null, micState = 'off'; // off | asking | live | denied
  let muted = false;
  try { muted = localStorage.getItem('splitscreen-voice-muted') === '1'; } catch (e) {}
  const micWaiters = [];
  const askMic = async () => {
    if (micState !== 'off') return;
    micState = 'asking'; render();
    const base = { noiseSuppression: true, autoGainControl: true, channelCount: 1 };
    try {
      // 'all' also cancels the game's own sound where the browser can (newer Chrome); else the usual.
      try { mic = await navigator.mediaDevices.getUserMedia({ audio: { ...base, echoCancellation: { ideal: 'all' } } }); }
      catch (e) { if (e.name === 'NotAllowedError' || e.name === 'SecurityError') throw e; mic = await navigator.mediaDevices.getUserMedia({ audio: { ...base, echoCancellation: true } }); }
      micState = 'live';
      for (const t of mic.getAudioTracks()) t.enabled = !muted;
      meter('me', mic);
      log('microphone on' + (muted ? ' (muted)' : ''));
      micWaiters.splice(0).forEach(f => f(mic));
    } catch (e) {
      micState = 'denied';
      log('no microphone (' + (e.name || e) + '): listening only');
    }
    render();
  };
  const withMic = f => { if (mic) f(mic); else micWaiters.push(f); };
  const setMuted = m => {
    muted = m;
    try { localStorage.setItem('splitscreen-voice-muted', m ? '1' : '0'); } catch (e) {}
    for (const t of mic?.getAudioTracks() ?? []) t.enabled = !m;
    render();
  };

  // ---- hearing: one <audio> per voice (the browser's echo canceller
  // knows what plays there), a level meter for "who talks" and ducking ----
  let ctx = null;
  const levels = new Map(); // key -> {analyser, buf, level, label, audio}
  const meter = (key, stream) => {
    try {
      ctx ??= new (window.warpAudioReal || window.AudioContext)();
      if (ctx.state !== 'running') ctx.resume().catch(() => {});
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 512;
      ctx.createMediaStreamSource(stream).connect(analyser);
      const old = levels.get(key);
      levels.set(key, { ...old, analyser, buf: new Float32Array(analyser.fftSize), level: 0 });
    } catch (e) {}
  };
  const unlockers = [];
  const play = (key, stream, label) => {
    let entry = levels.get(key);
    if (entry?.audio) { entry.audio.srcObject = stream; }
    else {
      const audio = document.createElement('audio');
      audio.autoplay = true;
      audio.srcObject = stream;
      document.body.appendChild(audio);
      audio.play().catch(() => unlockers.push(audio));
      levels.set(key, { ...entry, audio });
    }
    meter(key, stream);
    levels.get(key).label = label;
    render();
  };
  const unlock = () => { unlockers.splice(0).forEach(a => a.play().catch(() => {})); if (ctx?.state === 'suspended') ctx.resume().catch(() => {}); };
  for (const e of ['pointerdown', 'keydown']) addEventListener(e, unlock, { capture: true });
  const forget = key => {
    const e = levels.get(key);
    if (e?.audio) { e.audio.srcObject = null; e.audio.remove(); }
    levels.delete(key);
    render();
  };
  const labels = new Map(); // stream id -> label (host tells followers)

  // ---- one perfect-negotiation link (polite: the follower) ----
  const link = async (send, polite, ontrack) => {
    const pc = new RTCPeerConnection({ iceServers: await iceServers() });
    let making = false, ignoring = false;
    pc.onnegotiationneeded = async () => {
      try { making = true; await pc.setLocalDescription(); send({ description: pc.localDescription }); }
      catch (e) { log('offer: ' + e); } finally { making = false; }
    };
    pc.onicecandidate = e => { if (e.candidate) send({ candidate: e.candidate }); };
    pc.ontrack = ontrack;
    const signal = async d => {
      try {
        if (d.description) {
          const collision = d.description.type === 'offer' && (making || pc.signalingState !== 'stable');
          ignoring = !polite && collision;
          if (ignoring) return;
          await pc.setRemoteDescription(d.description);
          if (d.description.type === 'offer') { await pc.setLocalDescription(); send({ description: pc.localDescription }); }
        } else if (d.candidate) {
          try { await pc.addIceCandidate(d.candidate); } catch (e) { if (!ignoring) throw e; }
        }
      } catch (e) { log('signal: ' + e); }
    };
    return { pc, signal };
  };

  // ---- the host page: relays every couch's voice to the others ----
  let couches = 0; // other couches connected now
  const host = code => {
    const peers = new Map(); // id -> {pc, signal, dc, senders: Map(sourceKey -> sender)}
    const sources = new Map(); // key -> {track, stream, label}
    let ws;
    const labelOf = id => 'Couch ' + (id + 1);
    const tell = (id, p) => {
      if (p.dc?.readyState !== 'open') return;
      const list = [...sources].filter(([key]) => key !== 'c' + id).map(([key, s]) => ({ stream: s.stream.id, label: s.label }));
      p.dc.send(JSON.stringify({ sources: list }));
    };
    // Each peer gets every source but its own.
    const sync = () => {
      for (const [id, p] of peers) {
        if (!p.pc) continue;
        for (const [key, s] of sources) {
          if (key === 'c' + id || p.senders.has(key)) continue;
          try { p.senders.set(key, p.pc.addTrack(s.track, s.stream)); } catch (e) { log('relay: ' + e); }
        }
        for (const [key, sender] of p.senders) {
          if (sources.has(key)) continue;
          try { p.pc.removeTrack(sender); } catch (e) {}
          p.senders.delete(key);
        }
        tell(id, p);
      }
      couches = peers.size;
      render();
    };
    const drop = id => {
      const p = peers.get(id);
      if (!p) return;
      p.pc?.close();
      peers.delete(id);
      sources.delete('c' + id);
      forget('c' + id);
      sync();
      log(labelOf(id) + ' left');
    };
    let refused = 0;
    const open = () => {
      ws = socket(`/v1/signal/voice-${code}?role=host`);
      if (!ws) {
        refused++;
        setTimeout(() => { if (current === code) open(); }, Math.min(5000 * 2 ** refused, 120000));
        return;
      }
      refused = 0;
      ws.onmessage = async ev => {
        let v; try { v = JSON.parse(ev.data); } catch (e) { return; }
        if (typeof v.left === 'number') return drop(v.left);
        if (typeof v.from !== 'number' || !v.data) return;
        const id = v.from;
        // Made once per couch; signals that come while it is made wait for it.
        let p = peers.get(id);
        if (!p) {
          let ready;
          p = { ready: new Promise(r => { ready = r; }), dc: null, senders: new Map() };
          peers.set(id, p);
          const send = data => ws.readyState === 1 && ws.send(JSON.stringify({ to: id, data }));
          const l = await link(send, false, e => {
            const track = e.track, stream = new MediaStream([track]);
            sources.set('c' + id, { track, stream, label: labelOf(id) });
            play('c' + id, stream, labelOf(id));
            track.onended = () => { sources.delete('c' + id); forget('c' + id); sync(); };
            sync();
          });
          Object.assign(p, l);
          p.pc.ondatachannel = e => { p.dc = e.channel; p.dc.onopen = () => { tell(id, p); askMic(); }; };
          p.pc.onconnectionstatechange = () => { if (p.pc.connectionState === 'failed') drop(id); };
          log(labelOf(id) + ' is here');
          ready();
          if (peers.get(id) !== p) { p.pc.close(); return; }
          sync();
        }
        await p.ready;
        if (peers.get(id) === p) p.signal(v.data);
      };
      ws.onclose = () => {
        for (const id of [...peers.keys()]) drop(id);
        if (current === code) setTimeout(() => { if (current === code) open(); }, 3000);
      };
    };
    withMic(m => { sources.set('host', { track: m.getAudioTracks()[0], stream: m, label: labelOf(0) }); sync(); });
    open();
    return () => { current = null; ws?.close(); };
  };

  // ---- a following page: one link to the host ----
  const follower = code => {
    let ws, l = null, retry = 2000, making = null;
    const open = () => {
      ws = socket(`/v1/signal/voice-${code}?role=follow`);
      if (!ws) { setTimeout(open, retry); retry = Math.min(retry * 2, 30000); return; }
      ws.onmessage = async ev => {
        let v; try { v = JSON.parse(ev.data); } catch (e) { return; }
        if (typeof v.you === 'number') {
          retry = 2000;
          const send = data => ws.readyState === 1 && ws.send(JSON.stringify({ to: 0, data }));
          let ready;
          making = new Promise(r => { ready = r; });
          l = await link(send, true, e => {
            const stream = e.streams[0] || new MediaStream([e.track]);
            const key = 's' + stream.id;
            play(key, stream, labels.get(stream.id) || 'Couch');
            e.track.onunmute = () => play(key, stream, labels.get(stream.id) || 'Couch');
            stream.onremovetrack = () => { if (!stream.getTracks().length) forget(key); };
          });
          const dc = l.pc.createDataChannel('voice');
          dc.onopen = () => { couches = 1; render(); askMic(); };
          dc.onclose = () => { couches = 0; render(); };
          dc.onmessage = e => {
            let m; try { m = JSON.parse(e.data); } catch (err) { return; }
            if (!Array.isArray(m.sources)) return;
            labels.clear();
            for (const s of m.sources) labels.set(s.stream, s.label);
            const live = new Set(m.sources.map(s => 's' + s.stream));
            for (const key of [...levels.keys()]) if (key.startsWith('s') && !live.has(key)) forget(key);
            for (const [key, e2] of levels) if (key.startsWith('s')) e2.label = labels.get(key.slice(1)) || e2.label;
            // The host is on, with or without a microphone.
            couches = Math.max(1, m.sources.length);
            render();
          };
          const mine = l;
          withMic(m => { if (l === mine) try { l.pc.addTrack(m.getAudioTracks()[0], m); } catch (e) { log('mic: ' + e); } });
          ready();
          return;
        }
        await making;
        if (v.data && l) l.signal(v.data);
      };
      ws.onclose = () => {
        l?.pc.close(); l = null; couches = 0;
        for (const key of [...levels.keys()]) if (key !== 'me') forget(key);
        // The host's voice room may not be open yet (404), or it left: try again.
        setTimeout(open, retry); retry = Math.min(retry * 2, 30000);
      };
    };
    open();
  };

  // ---- the chip: who is on, who talks, is my mic live ----
  const style = document.createElement('style');
  style.textContent = `
#voice-chip{position:fixed;top:16px;left:16px;z-index:5;display:none;align-items:center;gap:10px;padding:8px 14px 8px 10px;border-radius:999px;
  background:var(--panel,rgba(13,16,32,.88));border:1px solid var(--line,rgba(255,255,255,.1));box-shadow:var(--shadow);backdrop-filter:blur(8px);
  color:var(--text,#eef0fc);font:600 14px/1.2 Outfit,system-ui,sans-serif;cursor:pointer;user-select:none}
#voice-chip.on{display:flex}
#voice-chip .mic{width:30px;height:30px;border-radius:50%;display:grid;place-items:center;background:rgba(255,255,255,.08);flex:none;transition:box-shadow .12s}
#voice-chip .mic svg{width:16px;height:16px}
#voice-chip.live .mic{background:var(--green,#3ddc97);color:var(--bg,#0d1020)}
#voice-chip.live.talking .mic{box-shadow:0 0 0 4px rgba(61,220,151,.35)}
#voice-chip.muted .mic{background:var(--red,#e2574c);color:var(--bg,#0d1020)}
#voice-chip small{display:block;color:var(--muted,#a8adc4);font-size:12px}
#voice-chip .who{display:flex;gap:6px;margin-left:4px}
#voice-chip .who i{font-style:normal;padding:3px 8px;border-radius:999px;background:rgba(255,255,255,.06);color:var(--muted,#a8adc4);font-size:12px;transition:background .12s,color .12s}
#voice-chip .who i.talking{background:rgba(61,220,151,.25);color:var(--text,#eef0fc)}
html[data-calm] #voice-chip:not(.talking-any){opacity:.55}`;
  document.head.appendChild(style);
  const chip = document.createElement('div');
  chip.id = 'voice-chip';
  chip.setAttribute('role', 'button');
  chip.title = 'Mute or unmute your microphone (or hold Back and press X)';
  const micIcon = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/></svg>';
  const offIcon = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3M4 4l16 16"/></svg>';
  chip.innerHTML = `<span class="mic"></span><span><span class="what"></span><small class="how"></small></span><span class="who"></span>`;
  chip.onclick = () => { if (micState === 'live') setMuted(!muted); else if (micState === 'off' || micState === 'denied') { micState = 'off'; askMic(); } };
  const mount = () => document.body ? document.body.appendChild(chip) : addEventListener('DOMContentLoaded', () => document.body.appendChild(chip));
  mount();
  let shown = '';
  function render() {
    const others = [...levels].filter(([k]) => k !== 'me');
    const talking = others.filter(([, e]) => e.level > 0.02);
    const me = levels.get('me');
    const state = couches ? micState : 'none';
    chip.className = (couches ? 'on ' : '') + (state === 'live' ? (muted ? 'muted' : 'live') : '') + (!muted && me?.level > 0.02 ? ' talking' : '') + (talking.length ? ' talking-any' : '');
    const what = state === 'live' ? (muted ? 'Muted' : 'Voice on') : state === 'asking' ? 'Allow the microphone' : state === 'denied' ? 'Listening only' : 'Voice';
    const n = Math.max(couches, others.length);
    const how = state === 'denied' ? 'Click to try the microphone again' : `${n} other couch${n === 1 ? '' : 'es'} · click to ${muted ? 'unmute' : 'mute'}`;
    const who = others.map(([k, e]) => `<i class="${e.level > 0.02 ? 'talking' : ''}">${(e.label || 'Couch').replace(/[<&]/g, '')}</i>`).join('');
    const key = chip.className + what + how + who;
    if (key === shown) return;
    shown = key;
    chip.querySelector('.mic').innerHTML = state === 'live' && muted ? offIcon : micIcon;
    chip.querySelector('.what').textContent = what;
    chip.querySelector('.how').textContent = how;
    chip.querySelector('.who').innerHTML = who;
  }

  // Levels ten times a second: talking marks and the game's ducking.
  let duck = 1;
  setInterval(() => {
    for (const e of levels.values()) {
      if (!e.analyser) continue;
      e.analyser.getFloatTimeDomainData(e.buf);
      let sum = 0; for (const x of e.buf) sum += x * x;
      const rms = Math.sqrt(sum / e.buf.length);
      e.level = Math.max(rms, e.level * 0.6);
    }
    const anyone = [...levels].some(([k, e]) => k !== 'me' && e.level > 0.02);
    duck = anyone ? 0.45 : Math.min(1, duck + 0.08);
    try { window.warpDuck?.(duck); } catch (e) {}
    render();
  }, 100);

  // ---- which room ----
  let current = null, stop = null;
  window.splitscreenVoice = {
    active: () => couches > 0,
    muted: () => muted || micState !== 'live',
    toggle: () => { if (micState === 'live') setMuted(!muted); else if (couches) { micState = 'off'; askMic(); } },
  };
  if (follow) { current = follow.toUpperCase(); follower(current); return; }
  // The host page's room code: on screen once the cloud gave one
  // (cloud.rs / index.html showJoin), and again after a new one.
  setInterval(() => {
    const code = (document.getElementById('warp-code')?.textContent || '').trim().toUpperCase();
    if (!/^[A-Z0-9]{4,12}$/.test(code) || code === current) return;
    stop?.();
    current = code;
    stop = host(code);
  }, 1000);
})();
