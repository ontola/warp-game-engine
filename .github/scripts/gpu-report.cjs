// The GPU checks' summary (gpu-checks.yml): one line per check.
'use strict';
const fs = require('fs');
const out = ['### GPU (Mancave) checks, reporting only\n'];
const first = (t) => String(t || '').split('\n')[0];
if (fs.existsSync('build/gpu/smoke.json'))
  for (const c of JSON.parse(fs.readFileSync('build/gpu/smoke.json')).results)
    out.push(`- ${c.ok ? 'ok' : '**FAIL**'} \`gpu:${c.name}\`: ${first(c.detail)}`);
if (fs.existsSync('build/gpu/sideways.json')) {
  const r = JSON.parse(fs.readFileSync('build/gpu/sideways.json'));
  out.push(`- ${r.error ? '**FAIL**' : 'ok'} \`gpu:sideways-controls\`: ${first(r.error || (r.checks || []).map((c) => c.name).join(', '))}`);
}
fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY || '/dev/stdout', out.join('\n') + '\n');
