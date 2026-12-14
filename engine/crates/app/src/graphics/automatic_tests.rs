use super::*;
use Adapter::{Constrained, Discrete, Unknown};
use Level::{High, Low, Medium};

const STANDARD: Profiles = Profiles {
    cost: Cost::Standard,
    floor: Medium,
    ceiling: High,
};
const HEAVY: Profiles = Profiles {
    cost: Cost::Demanding,
    ..STANDARD
};
const FAST: Frame = Frame {
    interval_ms: 16.67,
    target_fps: 60.0,
    scale: 1.0,
    rung: 0,
    busy: false,
};
const SLOW: Frame = Frame {
    interval_ms: 27.0,
    ..FAST
};
const SETTLE: usize = 45;

fn feed(s: &mut Session, n: usize, frame: Frame, full_room: bool) {
    for _ in 0..n {
        s.observe(frame, full_room);
    }
}

fn choose(s: &Session, adapter: Adapter) -> Plan {
    s.choose("growing-guns", 1, STANDARD, adapter, None)
}

#[test]
fn adapter_is_a_hint_and_explicit_choices_win() {
    let s = Session::default();
    for (name, mobile, software, adapter, level) in [
        ("nvidia blackwell", false, false, Discrete, High),
        ("AMD Radeon", false, false, Discrete, High),
        ("", false, false, Unknown, Medium),
        ("NVIDIA", true, false, Constrained, Medium),
        ("NVIDIA", false, true, Constrained, Medium),
        ("Google SwiftShader", false, false, Constrained, Medium),
    ] {
        let detected = Adapter::classify(name, mobile, software);
        assert_eq!(detected, adapter);
        assert_eq!(choose(&s, detected).level, level);
    }
    assert_eq!(
        s.choose("growing-guns", 1, STANDARD, Discrete, Some(Low))
            .level,
        Low
    );
    assert_eq!(
        s.choose(
            "single",
            1,
            Profiles {
                ceiling: Medium,
                ..STANDARD
            },
            Discrete,
            None
        )
        .level,
        Medium
    );
}

#[test]
fn forward_room_never_certifies_an_expensive_scene() {
    let mut s = Session::default();
    feed(&mut s, 400, FAST, false);
    assert_eq!(s.room_headroom(), Some(true));
    assert_eq!(choose(&s, Unknown).level, Medium);
    feed(&mut s, SETTLE + 3 * WINDOW - 1, FAST, true);
    assert_eq!(choose(&s, Unknown).level, Medium);
    s.observe(FAST, true);
    assert_eq!(choose(&s, Unknown).level, High);
    assert_eq!(s.choose("sideways", 1, HEAVY, Unknown, None).level, Medium);
    assert_eq!(choose(&s, Constrained).level, Medium);
}

#[test]
fn busy_periods_spikes_and_single_slow_windows_cannot_demote() {
    let mut s = Session::default();
    for _ in 0..5 {
        feed(&mut s, 500, Frame { busy: true, ..SLOW }, true);
        feed(&mut s, SETTLE + WINDOW, SLOW, true);
    }
    for ms in [0.0, f64::NAN, 250.0, 17000.0] {
        feed(
            &mut s,
            180,
            Frame {
                interval_ms: ms,
                ..FAST
            },
            true,
        );
    }
    assert_eq!(s.room_headroom(), None);
    assert_eq!(choose(&s, Discrete).level, High);
    for _ in 0..3 {
        feed(&mut s, WINDOW - 3, FAST, true);
        feed(&mut s, 3, SLOW, true);
    }
    assert_eq!(s.room_headroom(), Some(true));
    feed(&mut s, WINDOW * 2 - 1, SLOW, true);
    assert_eq!(choose(&s, Discrete).level, High);
    s.observe(SLOW, true);
    assert_eq!(choose(&s, Discrete).level, Medium);
    feed(&mut s, WINDOW * 2, FAST, true);
    assert_eq!(choose(&s, Discrete).level, Medium);
    feed(&mut s, WINDOW, FAST, true);
    assert_eq!(choose(&s, Discrete).level, High);
}

#[test]
fn unnamed_adapter_learns_from_play_and_does_not_alternate() {
    let mut s = Session::default();
    s.switch(Some(choose(&s, Unknown)));
    feed(&mut s, SETTLE + 3 * WINDOW, FAST, false);
    assert_eq!(s.active().unwrap().level, Medium);
    let parked = s.switch(None);
    assert_eq!(choose(&s, Unknown).level, High);
    s.switch(parked);
    assert_eq!(s.active().unwrap().level, Medium);
    s.switch(Some(choose(&s, Unknown)));
    feed(&mut s, SETTLE + 2 * WINDOW, SLOW, false);
    assert_eq!(s.active().unwrap().level, High);
    s.switch(None);
    for _ in 0..3 {
        let next = choose(&s, Unknown);
        assert_eq!(next.level, Medium);
        s.switch(Some(next));
        feed(&mut s, 500, FAST, false);
        s.switch(None);
    }
}

#[test]
fn lower_resolution_is_evidence_of_cost_only_for_matching_seats() {
    let mut s = Session::default();
    s.switch(Some(s.choose("sideways", 2, HEAVY, Unknown, None)));
    feed(
        &mut s,
        320,
        Frame {
            scale: 0.70,
            rung: 6,
            ..FAST
        },
        false,
    );
    s.switch(None);
    let again = s.choose("sideways", 2, HEAVY, Discrete, None);
    assert_eq!((again.level, again.start_rung), (Medium, 6));
    let solo = s.choose("sideways", 1, HEAVY, Discrete, None);
    assert_eq!((solo.level, solo.start_rung), (High, 0));
    assert_eq!(
        s.choose("spaceracer", 2, HEAVY, Discrete, None).level,
        Medium
    );
    assert_eq!(choose(&s, Discrete).level, High);
}

#[test]
fn only_comparable_measurements_can_promote_a_different_game() {
    let mut s = Session::default();
    let light = Profiles {
        cost: Cost::Light,
        floor: High,
        ceiling: High,
    };
    s.switch(Some(s.choose("neon-trails", 1, light, Unknown, None)));
    feed(&mut s, 400, FAST, false);
    assert_eq!(choose(&s, Unknown).level, Medium);
    s.switch(Some(s.choose(
        "warp-theft-auto",
        1,
        Profiles {
            floor: High,
            ..HEAVY
        },
        Unknown,
        None,
    )));
    feed(&mut s, 400, FAST, false);
    assert_eq!(choose(&s, Unknown).level, High);
    assert_eq!(
        s.choose("spellstorm", 2, STANDARD, Unknown, None).level,
        Medium
    );
}

#[test]
fn manual_play_cannot_train_auto_and_refresh_changes_reset_the_window() {
    let mut s = Session::default();
    s.switch(Some(s.choose(
        "growing-guns",
        1,
        STANDARD,
        Discrete,
        Some(High),
    )));
    feed(&mut s, 420, SLOW, false);
    s.switch(None);
    assert_eq!(choose(&s, Discrete).level, High);
    feed(&mut s, SETTLE + WINDOW, SLOW, true);
    feed(
        &mut s,
        WINDOW,
        Frame {
            target_fps: 120.0,
            ..SLOW
        },
        true,
    );
    assert_eq!(s.room_headroom(), None);
}
