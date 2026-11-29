//! Pure domain types for the transit service (R1 scaffold).
//!
//! Mode convention (owner decision, Nov 2026): Tunis light rail and TGM are
//! `metro`, never `tram`. Genuine trams, if any, stay `tram`.

use serde::{Deserialize, Serialize};

/// Rider-facing mode. Mirrors Python `domain/modes.py` USER_MODES.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Bus,
    Rural,
    Tram,
    Metro,
    Train,
    Louaj,
    Taxi,
    Walk,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Bus => "bus",
            Mode::Rural => "rural",
            Mode::Tram => "tram",
            Mode::Metro => "metro",
            Mode::Train => "train",
            Mode::Louaj => "louaj",
            Mode::Taxi => "taxi",
            Mode::Walk => "walk",
        }
    }

    /// Normalise a raw seed mode. `light_rail` (TGM / Tunis light rail) is
    /// `metro` per the owner's final decision; `rail` folds to `train` only
    /// for labels/fares (raw mode still drives speed in R2).
    pub fn from_seed(raw: &str) -> Option<Self> {
        match raw {
            "bus" => Some(Mode::Bus),
            "rural" => Some(Mode::Rural),
            "tram" => Some(Mode::Tram),
            "metro" | "light_rail" => Some(Mode::Metro),
            "train" | "rail" => Some(Mode::Train),
            "louage" | "louaj" | "share_taxi" => Some(Mode::Louaj),
            "taxi" => Some(Mode::Taxi),
            "walk" | "foot" => Some(Mode::Walk),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_rail_is_metro_not_tram() {
        assert_eq!(Mode::from_seed("light_rail"), Some(Mode::Metro));
        assert_ne!(Mode::from_seed("light_rail"), Some(Mode::Tram));
        assert_eq!(Mode::from_seed("tram"), Some(Mode::Tram));
    }
}
