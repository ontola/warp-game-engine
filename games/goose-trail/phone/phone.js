/* A goose's phone: on your turn two dice to flick off the screen, then the dice as they fell and a map of where everyone is. */
(() => {
  const $ = id => document.getElementById(id);
  const PIPS = { 1: [5], 2: [1, 9], 3: [1, 5, 9], 4: [1, 3, 7, 9], 5: [1, 3, 5, 7, 9], 6: [1, 3, 4, 6, 7, 9] };
  let state = null, shown = null, pending = false;
  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  function die(el, n) {
    if (el.dataset.n === String(n || '')) return;
    el.dataset.n = n || '';
    el.replaceChildren();
    if (!n) return;
    for (let c = 1; c <= 9; c++) {
      const i = document.createElement('i');
      if (!PIPS[n].includes(c)) i.style.visibility = 'hidden';
      el.append(i);
    }
  }
  const NOTES = { inn: 'resting at the inn', well: 'in the well', prison: 'locked up' };
  function words(s) {
    const e = s.last;
    if (!e) return '';
    const who = s.players[e.player - 1];
    const name = who?.you ? 'You' : who?.name || '?';
    const sum = e.dice[0] + e.dice[1];
    let t = `${name} threw ${sum}`;
    const kinds = (Array.isArray(e.steps) ? e.steps : []).map(x => x[1]);
    if (kinds.includes('goose')) t += ', flew on a goose';
    if (kinds.includes('bridge')) t += ', crossed the bridge';
    if (kinds.includes('maze')) t += ', got lost in the maze';
    if (kinds.includes('skeleton')) t += ', met the skeleton';
    if (kinds.includes('jump')) t += ', a lucky first throw';
    t += ` and ${name === 'You' ? 'stand' : 'stands'} on ${e.to}`;
    if (NOTES[e.note]) t += `, ${NOTES[e.note]}`;
    if (e.freed) t += `. ${s.players[e.freed - 1].name} is free`;
    return t + '.';
  }
  function draw(s) {
    const map = $('map');
    $('players').replaceChildren();
    s.players.forEach((p, i) => {
      const turn = i + 1 === s.turn && s.phase === 'play';
      let mark = map.children[i];
      if (!mark) map.append(mark = el('span'));
      mark.className = (p.you ? 'you ' : '') + (turn ? 'turn' : '');
      mark.style.setProperty('--c', p.color);
      // Geese on one square stand side by side.
      const same = s.players.filter(q => q.pos === p.pos), k = same.indexOf(p) - (same.length - 1) / 2;
      mark.style.left = `calc(${s.trail[p.pos * 2]}% + ${k * 13}px)`;
      mark.style.top = `${s.trail[p.pos * 2 + 1]}%`;
      const li = el('li', turn ? 'turn' : ''), who = el('span');
      li.style.setProperty('--c', p.color);
      const note = NOTES[p.stuck] || (p.rest ? NOTES.inn : '');
      who.append(el('b', '', p.name + (p.you ? ' · you' : '')),
        el('small', p.stuck ? 'stuck' : '', note ? note[0].toUpperCase() + note.slice(1) : p.pos === 63 ? 'Home' : p.pos ? `${63 - p.pos} to go` : 'At the gate'));
      li.append(el('span', 'dot'), who, el('span', 'where', p.pos));
      $('players').append(li);
    });
    while (map.children.length > s.players.length) map.lastChild.remove();
  }
  function receive(data) {
    if (data.type === 'error') { $('notice').textContent = data.text; pending = false; if (state?.yours) lay(); return; }
    if (data.type !== 'state') return;
    const was = state?.yours;
    state = data; pending = false;
    $('notice').textContent = '';
    $('reconnecting').hidden = true; $('game').hidden = false;
    const me = data.players[data.you - 1];
    document.documentElement.style.setProperty('--mine', me ? me.color : '#e8dcc4');
    const turn = data.players[data.turn - 1];
    // The phone waits for the TV to finish the winning throw.
    const over = data.phase === 'over' && !data.busy;
    if (over) {
      const w = data.players[data.winner - 1];
      $('headline').textContent = w?.you ? 'You win!' : `${w?.name} wins!`;
    } else if (data.busy) {
      $('headline').textContent = 'Look at the TV';
    } else if (data.yours) {
      $('headline').textContent = 'Your turn!';
    } else if (!me) {
      $('headline').textContent = 'Watching this game';
    } else {
      $('headline').textContent = `${turn.name}'s turn`;
    }
    $('status').classList.toggle('yours', !!data.yours);
    // While the TV plays a throw, the phone does not tell how it ends.
    if (!data.busy) shown = data;
    $('detail').textContent = data.busy ? '' : words(data);
    // The dice are the ones on the TV: they roll while those do.
    const rolling = data.busy && !data.landed;
    $('dice').classList.toggle('rolling', rolling);
    const dice = rolling ? [] : data.last?.dice || [];
    die($('d1'), dice[0]); die($('d2'), dice[1]);
    if (data.yours && !was) lay();
    if (!data.yours) $('cast').hidden = true;
    $('dice').hidden = over;
    $('again').hidden = !over;
    draw(shown || { ...data, players: data.players.map((p, i) => i + 1 === data.last?.player ? { ...p, pos: data.last.from, stuck: '', rest: 0 } : p) });
    if (data.yours && !was) navigator.vibrate?.([60, 40, 60]);
  }
  const game = GameNight.connect(receive, status => {
    pending = false;
    $('reconnecting').hidden = status === 'connected' && !!state;
    // A throw that got lost with the connection can be done again.
    if (state?.yours) lay();
    if (status === 'connected') queueMicrotask(() => game.send({ action: 'sync' }));
  });
  // The hand: both dice follow the finger and leave the screen with its speed.
  // How hard the flick was tells how far they roll on the TV, not what they show.
  const hand = $('hand'), cast = $('cast');
  let grip = null, trail = [];
  function lay() {
    grip = null;
    cast.hidden = false;
    cast.classList.remove('thrown', 'held');
    hand.style.transform = '';
    die($('h1'), 1 + Math.floor(Math.random() * 6)); die($('h2'), 1 + Math.floor(Math.random() * 6));
  }
  function fling(power, aim) {
    if (pending || !state?.yours) return;
    pending = true;
    cast.classList.remove('held'); cast.classList.add('thrown');
    hand.style.transitionDuration = `${Math.round(420 - 220 * power)}ms`;
    hand.style.transform = `translate(${aim * innerWidth * 0.6}px, ${-innerHeight * 1.1}px) rotate(${aim * 60 + 200 + 260 * power}deg)`;
    navigator.vibrate?.(20 + Math.round(40 * power));
    game.send({ action: 'throw', power, aim });
    // No answer: the dice come back to be thrown again.
    setTimeout(() => { if (pending && state?.yours) { pending = false; lay(); } }, 3000);
  }
  const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
  cast.onpointerdown = e => {
    if (grip || pending) return;
    grip = { id: e.pointerId, x: e.clientX, y: e.clientY };
    trail = [{ x: e.clientX, y: e.clientY, t: e.timeStamp }];
    cast.setPointerCapture(e.pointerId);
    cast.classList.add('held');
    hand.style.transitionDuration = '0ms';
  };
  cast.onpointermove = e => {
    if (e.pointerId !== grip?.id) return;
    trail.push({ x: e.clientX, y: e.clientY, t: e.timeStamp });
    const dx = e.clientX - grip.x, dy = e.clientY - grip.y;
    hand.style.transform = `translate(${dx}px, ${dy}px) rotate(${clamp(dx / 6, -30, 30)}deg)`;
  };
  function release(e, lost) {
    if (e.pointerId !== grip?.id) return;
    const from = grip;
    grip = null;
    cast.classList.remove('held');
    hand.style.transitionDuration = '';
    const dx = e.clientX - from.x, dy = e.clientY - from.y;
    // The speed of the last tenth of a second, in screens per second.
    const late = trail.filter(p => e.timeStamp - p.t < 100), first = late[0] || trail[trail.length - 1];
    const dt = Math.max(16, e.timeStamp - first.t) / 1000;
    const vy = (first.y - e.clientY) / innerHeight / dt, vx = (e.clientX - first.x) / innerHeight / dt;
    if (!lost && vy > 0.35 && dy < -20) fling(clamp((vy - 0.5) / 3.5, 0, 1), clamp(vx / vy, -1, 1));
    // Let go high up, or a tap on the dice: a soft and an ordinary throw.
    else if (!lost && dy < -innerHeight * 0.3) fling(0, clamp(dx / -dy, -1, 1));
    else if (!lost && Math.hypot(dx, dy) < 10 && within(hand, e)) fling(0.45, 0);
    else hand.style.transform = '';
  }
  function within(el, e) {
    const r = el.getBoundingClientRect();
    return e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom;
  }
  cast.onpointerup = e => release(e, false);
  cast.onpointercancel = e => release(e, true);
  // The keyboard and screen readers press it (a finger's click has a detail).
  hand.onclick = e => { if (e.detail === 0) fling(0.45, 0); };
  $('again').onclick = () => { if (!pending) { pending = true; game.send({ action: 'again' }); } };
})();
