/* Only this player's view arrives here: own ranks, the other side's only
   where a battle revealed them. Legal moves come from the game. */
(() => {
  const $ = id => document.getElementById(id);
  const KINDS = {
    crown: { rank: '♛', name: 'Crown', count: 1, note: 'Lose it and you lose. Never moves.' },
    trap: { rank: '✹', name: 'Trap', count: 2, note: 'Blows up any attacker but a Sapper. Never moves.' },
    spy: { rank: '1', name: 'Spy', count: 1, note: 'Slays the Dragon when the Spy attacks.' },
    scout: { rank: '2', name: 'Scout', count: 3, note: 'Runs any distance in a straight line.' },
    sapper: { rank: '3', name: 'Sapper', count: 2, note: 'Defuses traps.' },
    soldier: { rank: '4', name: 'Soldier', count: 2, note: '' },
    knight: { rank: '5', name: 'Knight', count: 2, note: '' },
    captain: { rank: '6', name: 'Captain', count: 1, note: '' },
    wizard: { rank: '7', name: 'Wizard', count: 1, note: '' },
    dragon: { rank: '8', name: 'Dragon', count: 1, note: 'Beats everyone, but fears the Spy.' },
  };
  const ORDER = ['dragon', 'wizard', 'captain', 'knight', 'soldier', 'sapper', 'scout', 'spy', 'trap', 'crown'];
  let state = null, online = false, selected = null, pending = false;

  // Legend once.
  for (const k of ORDER) {
    const li = document.createElement('li'), r = document.createElement('span'), t = document.createElement('span');
    r.className = 'piece t1'; r.style.width = '44px'; r.style.height = '44px';
    r.innerHTML = '<span class="rank"></span>';
    r.firstChild.textContent = KINDS[k].rank;
    t.innerHTML = '<span></span> <span class="count"></span><br><span class="note"></span>';
    t.children[0].textContent = KINDS[k].name;
    t.children[1].textContent = `×${KINDS[k].count}`;
    t.children[3].textContent = KINDS[k].note;
    li.append(r, t); $('kinds').append(li);
  }

  const team = () => state?.you?.team || 1;
  // Your own back row is at the bottom of your screen.
  function screen(x, y) {
    return team() === 2 ? { col: 7 - x, row: y } : { col: x, row: 7 - y };
  }
  const lake = (x, y) => (x === 2 || x === 5) && (y === 3 || y === 4);
  const home = (t, x, y) => (t === 1 ? y <= 1 : y >= 6);
  function slot(x, y) {
    // Matches rules.home: front row first, left to right as the team sees it.
    if (team() === 1) return (1 - y) * 8 + x + 1;
    return (y - 6) * 8 + (7 - x) + 1;
  }

  function piece(p, mine) {
    const el = document.createElement('span');
    el.className = `piece t${p.team}`;
    if (p.kind) {
      const r = document.createElement('span'), n = document.createElement('span');
      r.className = 'rank'; r.textContent = KINDS[p.kind].rank;
      n.className = 'name'; n.textContent = KINDS[p.kind].name;
      el.append(r, n);
      if (!mine) el.classList.add('known');
    } else {
      el.classList.add('secret');
      const f = document.createElement('span');
      f.className = 'flag'; f.textContent = '⚑';
      el.append(f);
      if (p.moved) { const m = document.createElement('span'); m.className = 'moved'; m.textContent = 'moved'; el.append(m); }
    }
    return el;
  }

  function render() {
    const s = state;
    const board = $('board');
    board.replaceChildren();
    const at = {};
    for (const p of s.board) at[`${p.x},${p.y}`] = p;
    const moves = s.moves && selected != null ? (s.moves[String(selected)] || []) : [];
    const targets = {};
    for (const m of moves) targets[`${m[0]},${m[1]}`] = m[2];
    const cells = [];
    for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) {
      const { col, row } = screen(x, y);
      cells.push({ x, y, order: row * 8 + col });
    }
    cells.sort((a, b) => a.order - b.order);
    for (const { x, y } of cells) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'cell' + ((x + y) % 2 ? ' alt' : '');
      if (lake(x, y)) { b.classList.add('lake'); b.disabled = true; b.setAttribute('aria-label', 'Lake'); }
      if (home(team(), x, y)) b.classList.add('home');
      const p = at[`${x},${y}`];
      const k = `${x},${y}`;
      if (k in targets) { b.classList.add('target'); if (targets[k]) b.classList.add('attack'); }
      if (s.last && s.phase !== 'setup') {
        if (s.last.fx === x && s.last.fy === y) b.classList.add('from');
        if (s.last.tx === x && s.last.ty === y) b.classList.add('to');
      }
      if (p) {
        const mine = p.team === team();
        const el = piece(p, mine);
        if (selected === p.id) el.classList.add('selected');
        else if (mine && s.moves && s.moves[String(p.id)]) el.classList.add('mover');
        b.append(el);
        b.setAttribute('aria-label', p.kind ? `${mine ? 'Your' : 'Enemy'} ${KINDS[p.kind].name}` : 'Enemy, unknown');
      }
      b.onclick = () => tap(x, y, p);
      board.append(b);
    }
  }

  function tap(x, y, p) {
    const s = state;
    if (!s || pending) return;
    if (s.phase === 'setup') {
      const ready = s.teams[team() - 1].ready;
      if (ready || !p || p.team !== team()) return;
      const here = slot(x, y);
      if (selected == null) { selected = here; markSetup(); return; }
      if (selected === here) { selected = null; markSetup(); return; }
      game.send({ action: 'swap', a: selected, b: here });
      navigator.vibrate?.(15);
      selected = null; pending = true;
      return;
    }
    if (!s.yours) return;
    const k = `${x},${y}`;
    const moves = selected != null ? (s.moves?.[String(selected)] || []) : [];
    const hit = moves.find(m => m[0] === x && m[1] === y);
    if (hit) {
      pending = true;
      game.send({ action: 'move', piece: selected, x, y, revision: s.revision });
      navigator.vibrate?.(hit[2] ? [30, 30, 60] : 20);
      selected = null; render();
      return;
    }
    if (p && p.team === team() && s.moves?.[String(p.id)]) selected = selected === p.id ? null : p.id;
    else selected = null;
    render();
  }

  // In setup the selection is a slot; show it on the piece standing there.
  function markSetup() {
    render();
    if (selected == null) return;
    for (const p of state.board) {
      if (p.team === team() && slot(p.x, p.y) === selected) {
        const { col, row } = screen(p.x, p.y);
        const el = $('board').children[row * 8 + col]?.querySelector('.piece');
        el?.classList.add('selected');
      }
    }
  }

  function words(e) {
    if (!e) return '';
    const name = k => KINDS[k]?.name || '?';
    const who = e.team === team() ? 'You' : 'They';
    if (e.kind === 'move') return `${who} moved a piece.`;
    if (e.why === 'crown') return `${name(e.akind)} took the Crown!`;
    if (e.why === 'trap') return `${name(e.akind)} hit a trap. Boom.`;
    if (e.why === 'defuse') return `Sapper defused a trap.`;
    if (e.why === 'spy') return `The Spy slew the Dragon!`;
    if (e.outcome === 'both') return `${name(e.akind)} and ${name(e.dkind)} both fell.`;
    const w = e.outcome === 'attacker' ? e.akind : e.dkind, l = e.outcome === 'attacker' ? e.dkind : e.akind;
    return `${name(w)} beat ${name(l)}.`;
  }

  function chips(target, list) {
    target.replaceChildren();
    if (!list.length) { target.textContent = '–'; return; }
    for (const k of ORDER) {
      const n = list.filter(x => x === k).length;
      if (!n) continue;
      const c = document.createElement('span');
      c.className = 'chip'; c.textContent = `${KINDS[k].name}${n > 1 ? ' ×' + n : ''}`;
      target.append(c);
    }
  }

  function receive(data) {
    if (data.type === 'error') { $('notice').textContent = data.text; pending = false; return; }
    if (data.type !== 'state' || !data.you) return;
    const changed = data.revision !== state?.revision || data.phase !== state?.phase;
    const wasYours = state?.yours;
    state = data; pending = false;
    if (changed) { $('notice').textContent = ''; if (data.phase !== 'setup') selected = null; }
    $('reconnecting').hidden = true; $('game').hidden = false;
    const t = team();
    document.body.classList.toggle('moon', t === 2);
    const side = $('side');
    side.hidden = !data.you.team;
    side.className = `side ${t === 2 ? 'moon' : 'sun'}`;
    side.textContent = data.you.team ? `${data.teams[t - 1].name} army` : 'Watching';
    const head = $('headline'), detail = $('detail');
    head.classList.toggle('yours', !!data.yours);
    $('setup').hidden = data.phase !== 'setup' || !data.you.team;
    $('over').hidden = data.phase !== 'over';
    if (data.phase === 'setup') {
      const mine = data.teams[t - 1], other = data.teams[2 - t];
      head.textContent = mine.ready ? 'Ready. Waiting…' : 'Set up your army';
      detail.textContent = other.ready ? `${other.name} army is ready.` : `${other.name} army is still setting up.`;
      $('ready').textContent = mine.ready ? '✓ Ready · tap to undo' : 'Ready';
      $('ready').classList.toggle('is-ready', mine.ready);
      $('shuffle').disabled = mine.ready;
    } else if (data.phase === 'over') {
      head.textContent = data.winner === 0 ? 'A draw' : data.winner === t ? 'Victory!' : 'Defeat';
      detail.textContent = data.reason === 'crown' ? (data.winner === t ? 'You took their Crown.' : 'They took your Crown.')
        : data.reason === 'stuck' ? 'One army could not move.' : 'No battle for a long time.';
    } else if (data.busy) {
      head.textContent = data.last?.kind === 'battle' ? 'Battle! Look at the TV' : 'Moving…';
      detail.textContent = words(data.last);
    } else if (data.yours) {
      head.textContent = 'Your move';
      detail.textContent = (data.last ? words(data.last) + ' ' : '') + 'Tap a piece, then where it goes.';
    } else {
      const turnTeam = data.teams[data.turn - 1];
      head.textContent = data.turn === t ? `${data.mover} to move` : `${turnTeam.name} army is thinking`;
      detail.textContent = words(data.last);
    }
    if (data.yours && !wasYours) navigator.vibrate?.([60, 40, 60]);
    chips($('fallen-you'), data.fallen[t - 1] || []);
    chips($('fallen-them'), data.fallen[2 - t] || []);
    if (data.phase === 'setup') markSetup(); else render();
  }

  const game = GameNight.connect(receive, status => {
    online = status === 'connected'; pending = false; selected = null;
    $('reconnecting').hidden = online && !!state;
    $('reconnecting').querySelector('h2').textContent = online ? 'Joining the battle' : 'Reconnecting…';
    if (online) queueMicrotask(() => game.send({ action: 'sync' }));
  });
  $('shuffle').onclick = () => { if (!pending) { selected = null; pending = true; game.send({ action: 'shuffle' }); } };
  $('ready').onclick = () => { if (!pending && state) { pending = true; game.send({ action: 'ready', ready: !state.teams[team() - 1].ready }); } };
  $('again').onclick = () => { if (!pending) { pending = true; game.send({ action: 'again' }); } };
})();
