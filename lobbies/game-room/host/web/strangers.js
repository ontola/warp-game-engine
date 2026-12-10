// "Play with strangers" (Joep, 29 November 2026: "omegle for gaming",
// "gewoon hoppa joinen en chatten"). /play/?strangers=1 asks the cloud for
// rooms open to strangers (GET /v1/rooms/strangers: Public rooms with a
// signed-in player and room for another couch) and follows one; there a
// "Next couch" button goes on to another and "Leave" back to your own room.
// Strangers only for the signed in (so a rule breaker can be banned);
// friends with your code never need to sign in.
// Public the first time (Joep, 29 November 2026: strangers only after a
// conscious switch): the room asks here, once per browser. Yes says the
// people talking are 16 or older and no young children join in; the room's
// switch then goes to Public (window.warp.confirm_public). A (or Enter)
// says yes, B (or Esc) keeps it Private.
window.splitscreenConfirmPublic = () => {
  if (document.getElementById('public-ask')) return;
  const box = document.createElement('div');
  box.id = 'public-ask';
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-label', 'Open this room to strangers?');
  box.innerHTML = `<style>
#public-ask{position:fixed;inset:0;z-index:8;display:grid;place-items:center;background:rgba(13,16,32,.55)}
#public-ask>div{width:min(460px,calc(100vw - 32px));box-sizing:border-box;padding:22px 24px;border-radius:18px;background:var(--panel,rgba(13,16,32,.95));border:1px solid var(--line,rgba(255,255,255,.1));box-shadow:var(--shadow);color:var(--text,#eef0fc);font:600 16px/1.45 Outfit,system-ui,sans-serif}
#public-ask small{display:block;color:var(--amber,#ffb454);font-weight:800;letter-spacing:.06em;text-transform:uppercase;font-size:12px;margin-bottom:6px}
#public-ask p{margin:0 0 18px;color:var(--muted,#a8adc4)}
#public-ask strong{display:block;font-size:22px;font-weight:800;margin-bottom:8px}
#public-ask nav{display:flex;gap:10px;justify-content:flex-end}
#public-ask button{min-height:44px;padding:0 18px;border:0;border-radius:12px;background:rgba(255,255,255,.1);color:var(--text,#eef0fc);font:800 15px Outfit,system-ui,sans-serif;cursor:pointer}
#public-ask button.go{background:var(--violet-deep,#5143ae);color:#fff}
#public-ask kbd{font:800 12px Outfit,system-ui;padding:1px 7px;border-radius:999px;margin-right:6px;background:rgba(255,255,255,.18)}</style>
<div><small>Public room</small><strong>Open this room to strangers?</strong>
<p>Signed-in players from other couches can then join your games and talk with you. Only say yes if everybody talking here is 16 or older and no young children join in. You can switch back to Private any time.</p>
<nav><button type="button" data-no><kbd>B</kbd>Keep it private</button><button type="button" class="go" data-yes><kbd>A</kbd>Yes, open it</button></nav></div>`;
  let timer = 0, before = null;
  const done = yes => {
    clearInterval(timer);
    removeEventListener('keydown', key, true);
    box.remove();
    if (!yes) return;
    try { localStorage.setItem('splitscreen-public-ok', String(Date.now())); } catch (e) {}
    window.warp?.confirm_public?.();
  };
  const key = e => {
    if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); done(true); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done(false); }
  };
  addEventListener('keydown', key, true);
  // Pads: the first press after the card shows (A is button 0, B button 1).
  timer = setInterval(() => {
    const down = [...(navigator.getGamepads?.() || [])].filter(Boolean).map(g => [g.buttons[0]?.pressed, g.buttons[1]?.pressed]);
    if (before) for (let i = 0; i < down.length; i++) {
      if (down[i][0] && !before[i]?.[0]) return done(true);
      if (down[i][1] && !before[i]?.[1]) return done(false);
    }
    before = down;
  }, 50);
  box.querySelector('[data-yes]').onclick = () => done(true);
  box.querySelector('[data-no]').onclick = () => done(false);
  document.body.appendChild(box);
};
(() => {
  const q = new URLSearchParams(location.search);
  if (!q.has('strangers') || q.get('cloud') === 'off') return;
  const origin = (q.get('cloud') || location.origin).replace(/\/+$/, '');
  const here = (q.get('follow') || '').toUpperCase();
  const own = () => { const u = new URL(location.href); for (const k of ['follow', 'strangers', 'r']) u.searchParams.delete(k); return u.pathname + u.search; };

  // Drawn by the room, as a card under its controller card: the same
  // component, type and buttons on every host (Joep, 10 December 2026: this
  // was an HTML card over the room's, in other type). window.warp.room_notice
  // takes it; a clicked button comes back as window.splitscreenNotice(id).
  let showing = '';
  let actions = {};
  let pending = null;
  const send = () => {
    if (pending === null) return;
    if (!window.warp?.room_notice) { setTimeout(send, 250); return; }
    window.warp.room_notice(pending);
    pending = null;
  };
  window.splitscreenNotice = id => {
    const act = actions[id];
    if (typeof act === 'string') location.href = act; else act?.(id);
  };
  const show = (kicker, title, line, buttons, busy) => {
    // The same card again (the search in the background): leave it be.
    const key = JSON.stringify([kicker, title, line, buttons.map(b => b[0]), !!busy]);
    if (key === showing) return;
    showing = key;
    actions = {};
    const list = buttons.map(([label, act, main], i) => { actions['b' + i] = act; return { id: 'b' + i, label, main: !!main }; });
    pending = JSON.stringify({ kicker, title, line, busy: !!busy, buttons: list });
    send();
  };
  const shown = () => showing !== '';

  const signIn = () => {
    try { localStorage.setItem('gamenight_after_login', JSON.stringify({ path: '/play/?strangers=1', until: Date.now() + 15 * 60 * 1000 })); } catch (e) {}
    location.href = origin + '/auth/login';
  };
  // Invite friends (Joep, 7 December 2026: with no couch open, the card
  // should get people to share their room): the share sheet where there is
  // one, else the link copied, with the room's own link (as its QR code).
  let invited = 'Invite friends';
  const looking = () => show('Play with strangers', 'Looking for a couch', 'Invite friends while you wait.', [[invited, invite, true], ['Stop looking', own()]], true);
  const invite = async () => {
    const room = await window.splitscreenRoom;
    const link = room ? `${room.origin}/?r=${room.room_code}` : location.origin + '/play/';
    try {
      if (navigator.share) { await navigator.share({ title: 'Splitscreen Club', text: 'Come play on my couch', url: link }); return; }
    } catch (err) { if (err?.name === 'AbortError') return; }
    try { await navigator.clipboard.writeText(link); invited = 'Link copied'; }
    catch (err) { invited = room ? `Code ${room.room_code}` : 'Invite friends'; }
    looking();
  };
  let again = 0;
  const next = async () => {
    // The first look: feedback at once. Later looks keep the card as it is.
    if (!shown()) show('Play with strangers', 'Looking for a couch', '', [], true);
    let r;
    try { r = await fetch(`${origin}/v1/rooms/strangers${here ? '?not=' + encodeURIComponent(here) : ''}`, { credentials: 'include' }); } catch (e) {}
    if (r?.status === 401) return show('Play with strangers', 'Sign in first', 'So everybody here knows who they talk to. Friends with your room code never need to.', [['Sign in', signIn, true], ['Not now', own()]]);
    const rooms = r?.ok ? (await r.json()).rooms || [] : null;
    if (!rooms) return show('Play with strangers', 'The club did not answer', 'Try again in a moment.', [['Try again', next, true], ['Stop looking', own()]]);
    // None open: keep looking by itself, a spinner showing it (Joep, 7
    // December 2026: no Look again button, just always a spinner).
    if (!rooms.length) { clearTimeout(again); again = setTimeout(next, 8000); }
    if (!rooms.length && here) return show('Play with strangers', 'Looking for another couch', 'Stay here meanwhile.', [['Leave', own()]], true);
    if (!rooms.length) return looking();
    // The emptiest few, one of them at random.
    const pick = rooms[Math.floor(Math.random() * Math.min(3, rooms.length))];
    const u = new URL(location.href);
    u.searchParams.set('follow', pick.code);
    u.searchParams.set('strangers', '1');
    u.searchParams.delete('r');
    location.replace(u);
  };
  window.splitscreenStrangers = { next };
  if (!here) { next(); return; }
  show('Play with strangers', 'You joined another couch', 'Say hi!', [['Next couch', next, true], ['Leave', own()]]);
})();
