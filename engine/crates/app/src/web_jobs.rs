//! Background jobs in a browser: CPU work that natively runs on its own
//! thread (a lighting bake, a player's body) runs in a few shared Web Workers
//! instead of stalling the page's only thread. A worker (`job-worker.js` beside the
//! page, lobbies/game-room/host) instantiates the page's own
//! wasm module and calls its `worker_job(name, input)` export, which picks
//! the game's job by name. Input and output are bytes: the game encodes
//! what the job needs.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// Up to MOST workers, started as jobs queue up; each does one job at a time
// (its module instance has its own memory, so all but one go when idle).
const MOST = Math.min(4, Math.max(1, (globalThis.navigator?.hardwareConcurrency || 2) - 1));
const workers = [], queue = [];
let next = 1, broken = '';
const fail = why => {
  broken = why;
  const lost = workers.map(w => w.job).concat(queue.splice(0)).filter(Boolean);
  for (const w of workers.splice(0)) w.terminate();
  for (const j of lost) j.done(why, null);
};
const start = () => {
  const g = globalThis;
  const base = g.document ? g.document.baseURI : g.location.href;
  const worker = new Worker(new URL('job-worker.js', base), {type: 'module'});
  worker.onmessage = ({data}) => {
    const job = worker.job;
    worker.job = null;
    if (data.crashed && workers.includes(worker)) workers.splice(workers.indexOf(worker), 1)[0].terminate();
    feed();
    if (job) job.done(data.error || null, data.output || null);
  };
  worker.onerror = e => fail(e.message || 'job worker failed');
  workers.push(worker);
  return worker;
};
const feed = () => {
  while (queue.length) {
    const worker = workers.find(w => !w.job) || (workers.length < MOST ? start() : null);
    if (!worker) return;
    const job = queue.shift();
    worker.job = job;
    worker.postMessage(job.message, [job.message.input.buffer]);
  }
  for (let i = workers.length - 1; i > 0; i--) if (!workers[i].job) workers.splice(i, 1)[0].terminate();
};
export function run_job(name, input, done) {
  const g = globalThis;
  const module = g.warpWasmModule;
  if (broken || !module || typeof Worker === 'undefined') { done(broken || 'no background worker here', null); return; }
  const version = g.document ? (g.document.documentElement.dataset.version || '') : (g.warpVersion || '');
  queue.push({message: {id: next++, name, input, module, version}, done});
  try { feed(); } catch (e) { fail(String(e?.message || e)); }
}
"#)]
extern "C" {
    fn run_job(name: &str, input: js_sys::Uint8Array, done: &JsValue);
}

/// Run job `name` with `input` in the background worker; `done` gets its
/// output on the page's thread later, or an error (no worker here, the job
/// failed): then do the work in place.
pub fn job(name: &str, input: Vec<u8>, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
    let callback = Closure::once_into_js(move |error: JsValue, output: JsValue| {
        match error.as_string() {
            Some(e) => done(Err(e)),
            None => done(output.dyn_into::<js_sys::Uint8Array>().map(|a| a.to_vec()).map_err(|_| "job: no output".to_string())),
        }
    });
    run_job(name, js_sys::Uint8Array::from(&input[..]), &callback);
}

/// [`job`], to wait for. The work starts now, not at the first `await`.
pub fn job_later(name: &str, input: Vec<u8>) -> impl std::future::Future<Output = Result<Vec<u8>, String>> + use<> {
    let answer = std::rc::Rc::new(std::cell::RefCell::new(None));
    let done = js_sys::Promise::new(&mut |resolve, _| {
        let answer = answer.clone();
        job(name, input.clone(), move |result| {
            *answer.borrow_mut() = Some(result);
            let _ = resolve.call0(&JsValue::UNDEFINED);
        });
    });
    async move {
        let _ = wasm_bindgen_futures::JsFuture::from(done).await;
        answer.borrow_mut().take().unwrap_or_else(|| Err("job: no answer".into()))
    }
}
