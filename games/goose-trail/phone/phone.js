/* A goose's phone: the big Throw button on your turn, the dice, and where everyone is. */
(() => {
  const $ = id => document.getElementById(id);
  const PIPS = { 1: [5], 2: [1, 9], 3: [1, 5, 9], 4: [1, 3, 7, 9], 5: [1, 3, 5, 7, 9], 6: [1, 3, 4, 6, 7, 9] };
  let state = null, pending = false;
  function die(el, n) {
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
    const kinds = e.steps.map(x => x[1]);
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
  function receive(data) {
    if (data.type === 'error') { $('notice').textContent = data.text; pending = false; return; }
    if (data.type !== 'state') return;
    const was = state?.yours;
    state = data; pending = false;
    $('notice').textContent = '';
    $('reconnecting').hidden = true; $('game').hidden = false;
    const me = data.players[data.you - 1];
    $('me').replaceChildren();
    if (me) {
      const d = document.createElement('span'); d.className = 'dot'; d.style.background = me.color;
      const n = document.createElement('span'); n.textContent = me.name;
      $('me').append(d, n);
    }
    const turn = data.players[data.turn - 1];
    if (data.phase === 'over') {
      const w = data.players[data.winner - 1];
      $('headline').textContent = w?.you ? 'You win!' : `${w?.name} wins!`;
    } else if (data.busy) {
      $('headline').textContent = 'Look at the TV…';
    } else if (data.yours) {
      $('headline').textContent = 'Your turn!';
    } else if (!me) {
      $('headline').textContent = 'Watching this game';
    } else {
      $('headline').textContent = `${turn.name}'s turn`;
    }
    $('detail').textContent = words(data);
    die($('d1'), data.last?.dice[0]); die($('d2'), data.last?.dice[1]);
    $('throw').disabled = !data.yours;
    $('throw').hidden = data.phase === 'over' || !me;
    $('again').hidden = data.phase !== 'over';
    $('players').replaceChildren();
    data.players.forEach((p, i) => {
      const li = document.createElement('li');
      if (i + 1 === data.turn && data.phase === 'play') li.className = 'turn';
      const d = document.createElement('span'); d.className = 'dot'; d.style.background = p.color;
      const n = document.createElement('span'); n.textContent = p.name + (p.you ? ' · you' : '');
      const note = NOTES[p.stuck] || (p.rest ? NOTES.inn : '');
      if (note) { const s = document.createElement('div'); s.className = 'note'; s.textContent = note; n.append(s); }
      const w = document.createElement('span'); w.className = 'where'; w.textContent = p.pos;
      li.append(d, n, w); $('players').append(li);
    });
    if (data.yours && !was) navigator.vibrate?.([60, 40, 60]);
  }
  const game = GameNight.connect(receive, status => {
    pending = false;
    $('reconnecting').hidden = status === 'connected' && !!state;
    if (status === 'connected') queueMicrotask(() => game.send({ action: 'sync' }));
  });
  $('throw').onclick = () => {
    if (pending || !state?.yours) return;
    pending = true; $('throw').disabled = true;
    navigator.vibrate?.(30);
    game.send({ action: 'throw' });
  };
  $('again').onclick = () => { if (!pending) { pending = true; game.send({ action: 'again' }); } };
})();
