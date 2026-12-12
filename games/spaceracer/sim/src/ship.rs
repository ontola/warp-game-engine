//! Chassis multipliers compose with the race tuning, never with the previous tick.
use crate::handling::HandlingGains;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ship {
    #[default]
    Interceptor,
    Phantom,
    Arrow,
    Titan,
    Viper,
    Comet,
}

impl Ship {
    pub const ALL: [Self; 6] = [
        Self::Interceptor,
        Self::Phantom,
        Self::Arrow,
        Self::Titan,
        Self::Viper,
        Self::Comet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Interceptor => "Interceptor",
            Self::Phantom => "Phantom",
            Self::Arrow => "Arrow",
            Self::Titan => "Titan",
            Self::Viper => "Viper",
            Self::Comet => "Comet",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Interceptor => "Balanced handling",
            Self::Phantom => "High speed, slow launch and loose grip",
            Self::Arrow => "Quick launch and steering, lower top speed",
            Self::Titan => "Heavy steering, reduced wall damage",
            Self::Viper => "High grip for precise corners",
            Self::Comet => "Loose grip and strong lateral thrust",
        }
    }

    pub fn speed(self) -> f64 {
        match self {
            Self::Phantom => 1.07,
            Self::Arrow => 0.96,
            Self::Comet => 0.98,
            _ => 1.,
        }
    }

    pub fn tune(self, mut g: HandlingGains) -> HandlingGains {
        let (thrust, turn, grip, strafe, wall) = match self {
            Self::Interceptor => return g,
            Self::Phantom => (0.82, 0.92, 0.78, 0.95, 1.20),
            Self::Arrow => (1.24, 1.12, 1.10, 1.05, 1.18),
            Self::Titan => (0.86, 0.82, 1.05, 0.78, 0.60),
            Self::Viper => (0.96, 1.05, 1.35, 0.92, 1.10),
            Self::Comet => (1.10, 1.08, 0.68, 1.25, 1.00),
        };
        g.thrust *= thrust;
        g.steering *= turn;
        g.lateral_grip *= grip;
        g.strafe *= strafe;
        g.rail_penalty *= wall;
        g
    }
}
