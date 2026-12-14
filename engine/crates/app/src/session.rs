//! Changes to the local roster during a round. Seats compact, simulation slots stay put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinResult {
    Joined,
    Queued,
    Rejected,
}

impl From<bool> for JoinResult {
    fn from(joined: bool) -> Self {
        if joined { Self::Joined } else { Self::Rejected }
    }
}

impl JoinResult {
    pub fn description(self) -> &'static str {
        match self {
            Self::Joined => "joined the game",
            Self::Queued => "queued for the next round",
            Self::Rejected => "did not join this game",
        }
    }
}

#[derive(Default)]
pub struct RoundRoster {
    departed: Vec<usize>,
    waiting: usize,
}

impl RoundRoster {
    pub fn active(&self, slots: usize) -> impl Iterator<Item = usize> + '_ {
        (0..slots).filter(|i| !self.departed.contains(i))
    }

    pub fn departed(&self, slot: usize) -> bool {
        self.departed.contains(&slot)
    }

    pub fn leave(&mut self, slots: usize, seat: usize) -> Option<usize> {
        let slot = self.active(slots).nth(seat)?;
        self.departed.push(slot);
        Some(slot)
    }

    pub fn next_count(&self, slots: usize) -> usize {
        self.active(slots).count() + self.waiting
    }

    pub fn queue(&mut self, slots: usize, limit: usize) -> JoinResult {
        if self.next_count(slots) >= limit {
            return JoinResult::Rejected;
        }
        self.waiting += 1;
        JoinResult::Queued
    }
}

#[test]
fn seats_compact_but_slots_stay_stable() {
    let mut r = RoundRoster::default();
    assert_eq!(r.queue(4, 4), JoinResult::Rejected);
    assert_eq!(r.leave(4, 1), Some(1));
    assert_eq!(r.leave(4, 1), Some(2));
    assert_eq!(r.leave(4, 2), None);
    assert_eq!(r.active(4).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(r.queue(4, 4), JoinResult::Queued);
    assert_eq!(r.next_count(4), 3);
}
