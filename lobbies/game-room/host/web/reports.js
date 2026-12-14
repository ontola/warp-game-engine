// Standalone overview. No Game Room startup, cloud client or telemetry.
(() => {
  'use strict';
  const byId = id => document.getElementById(id);
  const dialog = document.querySelector('dialog');
  const filter = byId('game');
  const status = byId('status');
  const refresh = byId('refresh');
  const dates = new Intl.DateTimeFormat(undefined, {dateStyle: 'medium', timeStyle: 'medium'});
  const label = value => value ? value[0].toUpperCase() + value.slice(1) : '—';
  let reports = [];
  let urls = [];

  function card(report) {
    const row = byId('report').content.firstElementChild.cloneNode(true);
    const date = new Date(report.savedAt);
    const time = row.querySelector('time');
    time.dateTime = date.toISOString();
    time.textContent = dates.format(date);
    row.querySelector('.meta span').textContent = '#' + report.id;
    row.querySelector('h2').textContent = report.title;
    row.querySelector('code').textContent = report.build || '—';
    const d = report.diagnostics;
    const frame = d.frame_width && d.frame_height ? d.frame_width + ' × ' + d.frame_height : '—';
    let scale = d.quality_slider;
    if (scale === 'auto') scale = 'Auto';
    else if (scale) scale = scale.replace('auto:', 'Auto ≤ ') + '%';
    const warning = {stopped: 'Game stopped', gpu: 'GPU warning', frame: 'Frame delay', none: 'None'};
    const loading = {idle: 'Inactive', loading: 'In progress', stalled: 'Stalled', warning: 'Warning'};
    const fields = [
      ['Players', report.players], ['Profile', label(report.profile)], ['Notice', warning[d.warning]],
      ['Graphics', label(d.graphics_mode)], ['Render scale', scale], ['Loading', loading[d.load_state]],
      ['Frame', frame], ['Room headroom', d.room_headroom == null ? '—' : d.room_headroom ? 'Yes' : 'No']
    ];
    for (const [name, value] of fields) {
      const term = document.createElement('dt');
      const detail = document.createElement('dd');
      term.textContent = name;
      detail.textContent = value ?? '—';
      const pair = document.createElement('div');
      pair.append(term, detail);
      row.querySelector('dl').append(pair);
    }
    if (report.screenshot instanceof Blob && report.screenshot.type === 'image/jpeg') {
      const url = URL.createObjectURL(report.screenshot);
      urls.push(url);
      const button = row.querySelector('.shot button');
      const placeholder = row.querySelector('.shot span');
      const image = button.querySelector('img');
      button.hidden = false;
      placeholder.hidden = true;
      button.setAttribute('aria-label', 'Enlarge screenshot for ' + report.title + ' at ' + time.textContent);
      image.onerror = () => { button.hidden = true; placeholder.hidden = false; };
      image.src = url;
      button.onclick = () => {
        byId('caption').textContent = report.title + ' · ' + time.textContent;
        const full = dialog.querySelector('img');
        full.src = url;
        full.alt = report.title + ' screenshot';
        const download = dialog.querySelector('a');
        download.href = url;
        download.download = report.game + '-' + report.id + '.jpg';
        dialog.showModal();
      };
    }
    return row;
  }

  function render() {
    urls.forEach(url => URL.revokeObjectURL(url));
    urls = [];
    const rows = reports.filter(r => !filter.value || r.game === filter.value);
    byId('count').textContent = rows.length + (rows.length === 1 ? ' report' : ' reports');
    byId('reports').replaceChildren(...rows.map(card));
    status.hidden = rows.length > 0;
    status.textContent = 'No reports saved yet. Open this page in the same browser and at the same address as the game.';
  }

  async function load() {
    if (dialog.open || refresh.disabled) return;
    refresh.disabled = true;
    try {
      reports = await window.warpReadLocalReports();
      const selected = filter.value;
      const games = new Map(reports.map(r => [r.game, r.title]));
      filter.replaceChildren(new Option('All games', ''));
      for (const [game, title] of games) filter.add(new Option(title, game));
      filter.hidden = games.size < 2;
      if (games.has(selected)) filter.value = selected;
      render();
    } catch {
      status.hidden = false;
      status.textContent = 'Could not read local reports. Check that this browser allows site storage on the local playtest address.';
    } finally { refresh.disabled = false; }
  }

  filter.onchange = render;
  byId('close').onclick = () => dialog.close();
  dialog.onclose = () => dialog.querySelector('img').removeAttribute('src');
  refresh.onclick = load;
  window.addEventListener('focus', load);
  load();
})();
