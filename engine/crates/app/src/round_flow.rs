//! Fixed-tick results phase. The game owns its worker and decides when to install it.
#[derive(Debug)]
pub struct RoundFlow {
    delay: u32,
    elapsed: u32,
}

impl RoundFlow {
    pub fn new(delay: u32) -> Self {
        Self { delay, elapsed: 0 }
    }
    pub fn reset(&mut self) {
        self.elapsed = 0;
    }
    pub fn tick_results(&mut self) {
        self.elapsed = self.elapsed.saturating_add(1);
    }
    pub fn rematch_ready(&self) -> bool {
        self.elapsed >= self.delay
    }
    pub fn next_ready(&self, loaded: bool) -> bool {
        self.rematch_ready() && loaded
    }
}

#[test]
fn loading_and_delay_are_independent() {
    let mut flow = RoundFlow::new(2);
    flow.tick_results();
    assert!(!flow.next_ready(true));
    flow.tick_results();
    assert!(flow.rematch_ready());
    assert!(!flow.next_ready(false));
    assert!(flow.next_ready(true));
    flow.reset();
    assert!(!flow.rematch_ready());
    assert!(RoundFlow::new(0).next_ready(true));
}
