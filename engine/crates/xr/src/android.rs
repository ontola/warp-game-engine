use anyhow::Result;
use android_activity::{AndroidApp, MainEvent, PollEvent, InputStatus};
use openxr as xr;
use crate::Game;
use std::time::Duration;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};


/// Keep lifecycle callbacks responsive even while the driver compiles pipelines.
/// The game is created on the render thread; it need not be Send.
pub fn run<G: Game + 'static>(app:AndroidApp, make:impl FnOnce()->Result<G,String> + Send + 'static)->Result<()> {
    // The eyes are RGBA8 sRGB swapchain images: renderers made from here on
    // make the low tier's sRGB pipelines with themselves, not in a frame.
    render::frame::set_direct_eyes_srgb(true);
    let stop=Arc::new(AtomicBool::new(false));
    let worker_app=app.clone(); let worker_stop=stop.clone();
    let worker=std::thread::Builder::new().name("warp-openxr".into()).spawn(move || {
        let vm=unsafe {jni::JavaVM::from_raw(worker_app.vm_as_ptr().cast())}?;
        let _attached=vm.attach_current_thread()?;
        let game=make().map_err(anyhow::Error::msg)?;
        if worker_stop.load(Ordering::Acquire) {return Ok(());}
        // OpenXR 0.22 performs xrInitializeLoaderKHR using this VM/activity before
        // enumerating extensions. AndroidApp keeps both valid throughout the loop.
        let platform=unsafe {xr::AndroidPlatformInfo::new(worker_app.vm_as_ptr().cast(),worker_app.activity_as_ptr().cast())};
        let entry=unsafe {xr::Entry::load(&platform)}?;
        crate::session::run(entry,&platform,game,worker_stop,crate::session::Present::Direct)
    })?;
    while !worker.is_finished() {
        app.poll_events(Some(Duration::from_millis(20)),|event| {
            match event {
                PollEvent::Main(MainEvent::Destroy)=>{stop.store(true,Ordering::Release);}
                PollEvent::Main(MainEvent::InputAvailable)=>{
                    // Touch gameplay is read through OpenXR, but Android key
                    // and motion events must still be acknowledged to prevent ANRs.
                    if let Ok(mut input)=app.input_events_iter() {while input.next(|_| InputStatus::Unhandled) {}}
                }
                _=>{}
            }
        });
        if stop.load(Ordering::Acquire) {std::thread::sleep(Duration::from_millis(20));}
    }
    worker.join().map_err(|_|anyhow::anyhow!("OpenXR worker panicked"))?
}

