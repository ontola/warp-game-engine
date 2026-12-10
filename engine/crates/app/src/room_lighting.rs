//! The browser lobby starts with compact lighting while its full pipelines compile.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RoomLighting {
    Compact,
    CompilingFull,
    FullReady,
    FullActive,
}

impl RoomLighting {
    pub(crate) fn compile_finished(self) -> Self {
        match self {
            Self::CompilingFull => Self::FullReady,
            state => state,
        }
    }

    /// The compiled lighting belongs to the lobby, even if a game is on
    /// screen when compilation finishes.
    pub(crate) fn can_activate(self, lobby_has_renderer: bool) -> bool {
        self == Self::FullReady && lobby_has_renderer
    }
}

#[cfg(test)]
mod tests {
    use super::RoomLighting::*;

    #[test]
    fn ready_lighting_waits_for_the_lobby_renderer() {
        assert!(!Compact.can_activate(true));
        assert!(!CompilingFull.can_activate(true));
        let ready = CompilingFull.compile_finished();
        assert_eq!(ready, FullReady);
        assert!(!ready.can_activate(false));
        assert!(ready.can_activate(true));
        assert!(!FullActive.compile_finished().can_activate(true));
        assert_eq!(Compact.compile_finished(), Compact);
    }
}
