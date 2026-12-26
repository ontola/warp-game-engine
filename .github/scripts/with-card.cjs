// Run a command and write what the graphics card does meanwhile, once a
// second: node with-card.cjs CARD.csv COMMAND ARGS... (gpu-checks.yml). The
// runner ends every process of a step with that step, so the recorder has to
// live inside it. Exits as the command does; without nvidia-smi it only runs it.
'use strict';
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');
const [file, command, ...args] = process.argv.slice(2);
const FIELDS =
  'timestamp,memory.used,memory.total,utilization.gpu,utilization.encoder,utilization.decoder,clocks.gr,power.draw,temperature.gpu';
fs.mkdirSync(path.dirname(file), { recursive: true });
const recorder = spawn('nvidia-smi', [`--query-gpu=${FIELDS}`, '--format=csv', '-l', '1'], {
  stdio: ['ignore', fs.openSync(file, 'w'), 'ignore'],
  windowsHide: true
});
recorder.on('error', (e) => console.log(`card not recorded: ${e.message}`));
const run = spawn(command, args, { stdio: 'inherit' });
const end = (code) => {
  recorder.kill();
  process.exitCode = code;
};
run.on('error', (e) => {
  console.error(e.message);
  end(1);
});
run.on('exit', (code) => end(code ?? 1));
