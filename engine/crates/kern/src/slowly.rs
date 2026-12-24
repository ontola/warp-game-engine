//! Long work on a thread that also has to draw (a browser page): written
//! once as `async`, it runs in a single go ([`at_once`]) or a slice at a time
//! ([`poll_for`]), and [`pause`] marks where it may stop. Between two slices
//! the caller may draw anything, so work that reads process-wide switches
//! needs them set again before each slice.
use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use web_time::{Duration, Instant};

thread_local! {
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static WAITED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// How long [`pause`] has waited on this thread, altogether.
pub fn waited() -> Duration { WAITED.get() }

/// Stop here if the slice is used up.
pub async fn pause() {
    let now = Instant::now();
    if UNTIL.get().is_none_or(|t| now < t) { return; }
    let mut stop = true;
    std::future::poll_fn(move |_| if std::mem::take(&mut stop) { Poll::Pending } else { Poll::Ready(()) }).await;
    WAITED.set(WAITED.get() + now.elapsed());
}

/// All of `work`, now.
pub fn at_once<T>(work: impl Future<Output = T>) -> T {
    let before = UNTIL.replace(None);
    let done = Box::pin(work).as_mut().poll(&mut Context::from_waker(Waker::noop()));
    UNTIL.set(before);
    match done { Poll::Ready(v) => v, Poll::Pending => unreachable!("only pause() waits, and it has no slice here") }
}

/// Go on with `work` for `ms` milliseconds, or until its next [`pause`] after
/// that; its result once it is done.
pub fn poll_for<T>(work: Pin<&mut impl Future<Output = T>>, ms: f32) -> Option<T> {
    let before = UNTIL.replace(Some(Instant::now() + Duration::from_secs_f32(ms / 1000.0)));
    let done = work.poll(&mut Context::from_waker(Waker::noop()));
    UNTIL.set(before);
    match done { Poll::Ready(v) => Some(v), Poll::Pending => None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_in_slices_gives_what_it_gives_at_once() {
        async fn sum() -> u32 { let mut s = 0; for i in 0..5 { s += i; pause().await; } s }
        assert_eq!(at_once(sum()), 10);
        let mut work = std::pin::pin!(sum());
        let mut slices = 1;
        let done = loop {
            // Work made at once inside a slice does not stop.
            assert_eq!(at_once(sum()), 10);
            match poll_for(work.as_mut(), 0.0) { Some(v) => break v, None => slices += 1 }
        };
        assert_eq!((done, slices), (10, 6));
    }
}
