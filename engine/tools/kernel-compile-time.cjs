#!/usr/bin/env node
'use strict';

// How long a browser takes to compile one shader kernel, and which part of it
// costs that time: each variant is the kernel with some functions emptied
// (they return zero), compiled alone, one after the other, never from a cache.
//
//   KERN_PIPELINE_LOG=/tmp/a.jsonl <any headless run of the game>
//   node engine/tools/kernel-compile-time.cjs /tmp/a.jsonl shade_full_light_terms \
//     --without fog_medium,fog_integrated --without irradiance_sample_at --runs 3 --hardware
//
// The log's `.modules` folder holds the shader text and each line the
// constants the engine compiled it with. --also ENTRY times another kernel of
// the log in the same run. Without --hardware Chromium runs on the machine's
// software Vulkan driver, which only checks that the variants compile.

const fs = require('fs'), http = require('http');

/// `source` with the bodies of the functions `names` replaced by a zero value.
function without(source, names) {
  for (const name of names) {
    const at = new RegExp(`^fn ${name}\\s*\\(`, 'm').exec(source);
    if (!at) throw new Error(`no function ${name}`);
    const open = source.indexOf('{', at.index);
    const type = /->\s*([^{]+)$/.exec(source.slice(at.index, open).trim());
    let depth = 0, end = open;
    for (; end < source.length; end++) {
      if (source.startsWith('//', end)) { end = source.indexOf('\n', end); continue; }
      if (source[end] === '{') depth++;
      if (source[end] === '}' && --depth === 0) break;
    }
    source = source.slice(0, open) + (type ? `{ return ${type[1].trim()}(); }` : '{}') + source.slice(end + 1);
  }
  return source;
}

/// The last compile of `entry` in a pipeline log: its shader and constants.
function kernel(log, entry) {
  const line = fs.readFileSync(log, 'utf8').split('\n').filter(Boolean).map(l => JSON.parse(l)).filter(l => l.kind === 'compute' && l.entry === entry).pop();
  if (!line) throw new Error(`${log} has no compute kernel ${entry}`);
  const constants = Object.fromEntries(line.constants.split(',').filter(Boolean).map(c => c.split('=')).map(([k, v]) => [k, +v]));
  return { source: fs.readFileSync(`${log}.modules/${line.module}.wgsl`, 'utf8'), constants };
}

function options(argv) {
  const o = { log: argv[0], entry: argv[1], without: [], also: [], runs: 1, hardware: false };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--hardware') o.hardware = true;
    else if (a === '--without') o.without.push(argv[++i].split(','));
    else if (a === '--also') o.also.push(argv[++i]);
    else if (a === '--runs') o.runs = +argv[++i];
    else throw new Error(`unknown option ${a}`);
  }
  if (!o.entry) throw new Error('usage: kernel-compile-time.cjs LOG ENTRY [--without FN,FN]... [--also ENTRY]... [--runs N] [--hardware]');
  return o;
}

async function main() {
  const o = options(process.argv.slice(2));
  const { source, constants } = kernel(o.log, o.entry);
  const variants = [{ name: o.entry, entry: o.entry, source, constants },
    ...o.also.map(entry => ({ name: entry, entry, ...kernel(o.log, entry) })),
    ...o.without.map(names => ({ name: `without ${names.join(', ')}`, entry: o.entry, source: without(source, names), constants }))];
  const server = http.createServer((_, r) => { r.setHeader('content-type', 'text/html'); r.end('<!doctype html><title>kernel compile time</title>'); });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const { chromium } = require('playwright');
  const times = variants.map(() => []);
  let failed = false;
  // A browser of its own for each run: its shader cache starts empty.
  for (let run = 0; run < o.runs; run++) {
    const browser = await chromium.launch({ headless: !o.hardware, args: ['--enable-unsafe-webgpu', '--ignore-gpu-blocklist', '--disable-gpu-watchdog',
      '--disable-gpu-process-crash-limit', '--mute-audio', ...(o.hardware ? [] : ['--enable-features=Vulkan', '--use-vulkan=native', '--disable-vulkan-surface','--enable-dawn-features=skip_validation'])] });
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    if (run === 0) console.log(await page.evaluate(async () => {
      const a = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
      return a ? `${a.info.vendor} ${a.info.architecture} ${a.info.description}` : 'no WebGPU adapter';
    }));
    // Every other run backwards, so no variant always goes first.
    const order = variants.map((_, i) => i);
    if (run % 2) order.reverse();
    for (const i of order) {
      const v = variants[i];
      // The driver has a cache of its own: a new entry point name misses it.
      const salted = `${v.entry}_t${Date.now()}`;
      const result = await page.evaluate(async ({ source, entry, constants }) => {
        const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
        const requiredLimits = {};
        for (const k in adapter.limits) if (k.startsWith('max')) requiredLimits[k] = adapter.limits[k];
        const device = await adapter.requestDevice({ requiredLimits, requiredFeatures: [...adapter.features] });
        try {
          const start = performance.now();
          const module = device.createShaderModule({ code: source });
          await device.createComputePipelineAsync({ layout: 'auto', compute: { module, entryPoint: entry, constants } });
          return { ms: performance.now() - start };
        } catch (e) { return { error: String(e.message || e) }; } finally { device.destroy(); }
      }, { source: v.source.replace(new RegExp(`fn ${v.entry}\\b`), `fn ${salted}`), entry: salted, constants: v.constants });
      if (result.error) { failed = true; console.error(`${v.name}: ${result.error.slice(0, 600)}`); } else times[i].push(result.ms);
    }
    await browser.close();
  }
  server.close();
  for (const [i, v] of variants.entries()) {
    const t = times[i].sort((a, b) => a - b);
    if (t.length) console.log(`${(t[t.length >> 1] / 1000).toFixed(2).padStart(7)} s [${(t[0] / 1000).toFixed(2)}-${(t[t.length - 1] / 1000).toFixed(2)}]  ${v.name}`);
  }
  process.exitCode = failed ? 1 : 0;
}

if (require.main === module) main().catch(e => { console.error(e); process.exit(1); });
module.exports = { without, kernel, options };
