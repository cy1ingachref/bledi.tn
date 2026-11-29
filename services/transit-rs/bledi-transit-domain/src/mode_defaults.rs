//! Per-mode defaults for derived wait/speed/fare values, ported from
//! Python `domain/mode_defaults.py`. All are estimates; official overrides win.

pub struct ModeDefault {
    pub headway_s: f64,
    pub speed_kmh: f64,
    pub fare_dinars: f64,
    pub source: &'static str,
    pub estimated: bool,
}

const BUS: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 22.0,
    fare_dinars: 0.50,
    source: "estimate: urban Tunisian bus (flat ticket)",
    estimated: true,
};
const TRAM: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 22.0,
    fare_dinars: 0.50,
    source: "estimate: tram (flat ticket)",
    estimated: true,
};
const METRO: ModeDefault = ModeDefault {
    headway_s: 300.0,
    speed_kmh: 30.0,
    fare_dinars: 0.60,
    source: "estimate: Tunis metro (flat ticket)",
    estimated: true,
};
const TRAIN: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 60.0,
    fare_dinars: 4.00,
    source: "estimate: SNCFT intercity base + per km",
    estimated: true,
};
const RAIL: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 55.0,
    fare_dinars: 4.00,
    source: "estimate: SNCFT regional base + per km",
    estimated: true,
};
const LOUAGE: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 100.0,
    fare_dinars: 1.00,
    source: "estimate: shared intercity van base + per km",
    estimated: true,
};
const TAXI: ModeDefault = ModeDefault {
    headway_s: 0.0,
    speed_kmh: 45.0,
    fare_dinars: 0.60,
    source: "estimate: taxi base + per km",
    estimated: true,
};
const RURAL: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 22.0,
    fare_dinars: 0.50,
    source: "estimate: rural bus as urban bus",
    estimated: true,
};
const RFR: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 22.0,
    fare_dinars: 0.50,
    source: "estimate: regional rail feeder as bus",
    estimated: true,
};
const WALK: ModeDefault = ModeDefault {
    headway_s: 0.0,
    speed_kmh: 4.5,
    fare_dinars: 0.00,
    source: "walking speed constant",
    estimated: true,
};
const UNKNOWN: ModeDefault = ModeDefault {
    headway_s: 600.0,
    speed_kmh: 22.0,
    fare_dinars: 0.50,
    source: "estimate: unknown mode priced as bus",
    estimated: true,
};

pub fn defaults_for(mode: &str) -> &'static ModeDefault {
    match mode {
        "bus" => &BUS,
        "tram" => &TRAM,
        "metro" => &METRO,
        "train" => &TRAIN,
        "rail" => &RAIL,
        "louage" | "louaj" => &LOUAGE,
        "taxi" => &TAXI,
        "rural" => &RURAL,
        "rfr" => &RFR,
        "walk" => &WALK,
        _ => &UNKNOWN,
    }
}
