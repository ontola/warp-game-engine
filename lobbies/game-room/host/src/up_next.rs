//! One in-flight download and one selection per page. A changed seat count
//! invalidates the scene but the game files are still the same.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Target {
    pub folder: String,
    pub players: usize,
}

#[derive(Default)]
pub(crate) struct Queue {
    active: Option<Target>,
    downloading: Option<String>,
    fetched: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Idle,
    Download,
    Prepare,
}

impl Queue {
    pub fn select(&mut self, next: Option<Target>) -> Action {
        self.active = next;
        let Some(next) = &self.active else { return Action::Idle };
        if self.downloading.is_some() { return Action::Idle; }
        if self.fetched.as_ref() == Some(&next.folder) { return Action::Prepare; }
        self.fetched = None;
        self.downloading = Some(next.folder.clone());
        Action::Download
    }

    pub fn wants(&self, folder: &str) -> bool {
        self.active.as_ref().is_some_and(|t| t.folder == folder)
    }

    pub fn downloaded(&mut self, folder: &str, success: bool) {
        if self.downloading.as_deref() != Some(folder) { return; }
        self.downloading = None;
        if success && self.wants(folder) {
            self.fetched = Some(folder.into());
        }
    }

    /// The foreground can consume cached files even when no scene was ready.
    pub fn play(&mut self) {
        self.active = None;
        self.fetched = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    fn target(folder: &str, players: usize) -> Option<Target> {
        Some(Target { folder: folder.into(), players })
    }
    #[test]
    fn first_pick_and_return_to_the_same_game_do_not_need_a_click() {
        let mut q = Queue::default();
        assert_eq!(q.select(target("a", 1)), Download);
        q.downloaded("a", true);
        assert_eq!(q.select(target("a", 1)), Prepare);
        assert_eq!(q.select(target("a", 2)), Prepare);
        q.play();
        assert_eq!(q.select(target("a", 1)), Download);
    }

    #[test]
    fn superseded_and_failed_fetches_cannot_warm_the_wrong_scene() {
        let mut q = Queue::default();
        assert_eq!(q.select(target("a", 1)), Download);
        assert_eq!(q.select(target("b", 2)), Idle);
        assert!(!q.wants("a"));
        q.downloaded("a", true);
        assert_eq!(q.select(target("b", 2)), Download);
        q.downloaded("b", false);
        assert_eq!(q.select(target("b", 2)), Download);
        q.downloaded("b", true);
        assert_eq!(q.select(target("b", 3)), Prepare);
        assert_eq!(q.select(None), Idle);
    }
    #[test]
    fn play_during_download_invalidates_completion() {
        let mut q = Queue::default();
        assert_eq!(q.select(target("a", 1)), Download);
        q.play();
        q.downloaded("a", true);
        assert_eq!(q.select(target("b", 1)), Download);
    }
}
