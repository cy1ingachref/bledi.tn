//! Transport mode taxonomy, ported from Python `domain/modes.py`.
//!
//! Owner decision (Nov 2026): `light_rail` is `metro` (Tunis light rail + TGM),
//! never `tram`. Genuine `tram` stays `tram`. Raw seed modes drive speed;
//! canonical modes are for labels/fares.

use std::collections::HashSet;

pub const USER_MODES: [&str; 8] = [
    "bus", "rural", "tram", "metro", "train", "louaj", "taxi", "walk",
];

/// Raw seed-mode aliases per user-facing mode. `light_rail` is intentionally
/// absent here: it is handled by [`canonical_mode`] as the owner decision.
pub const MODE_ALIASES: [(&str, &[&str]); 8] = [
    ("bus", &["bus", "rfr"]),
    (
        "rural",
        &[
            "rural",
            "transport_rural",
            "transport_rurale",
            "نقل_ريفي",
            "nakel_rifi",
        ],
    ),
    ("tram", &["tram"]),
    ("metro", &["metro"]),
    ("train", &["train", "rail"]),
    (
        "louaj",
        &[
            "louaj",
            "louage",
            "louage_red",
            "louage_blue",
            "louage_green",
        ],
    ),
    ("taxi", &["taxi"]),
    ("walk", &["walk"]),
];

pub const MODE_LABELS_FR: [(&str, &str); 9] = [
    ("bus", "Bus"),
    ("rural", "Transport rural"),
    ("tram", "Tramway"),
    ("metro", "Metro"),
    ("train", "Train"),
    ("louaj", "Louage"),
    ("taxi", "Taxi"),
    ("walk", "Marche"),
    ("unclassified", "Non classé"),
];

pub fn label_fr(mode: &str) -> &str {
    let raw = mode.trim().to_lowercase();
    MODE_LABELS_FR
        .iter()
        .find(|(k, _)| *k == raw)
        .or_else(|| {
            MODE_LABELS_FR
                .iter()
                .find(|(k, _)| *k == canonical_mode(mode))
        })
        .map(|(_, v)| *v)
        .unwrap_or(mode)
}

/// Map a raw seed mode onto USER_MODES. Unknown -> bus (a scheduled line stays
/// scheduled). `light_rail` -> metro per owner decision.
pub fn canonical_mode(raw: &str) -> &'static str {
    let r = raw.trim().to_lowercase();
    if r == "light_rail" {
        return "metro";
    }
    for (mode, aliases) in MODE_ALIASES {
        if aliases.contains(&r.as_str()) {
            return mode;
        }
    }
    "bus"
}

fn all_raw_modes() -> HashSet<String> {
    let mut out = HashSet::new();
    for (_, aliases) in MODE_ALIASES {
        for a in aliases {
            out.insert((*a).to_string());
        }
    }
    out
}

fn expand(names: &[String], what: &str) -> Result<HashSet<String>, String> {
    let known = all_raw_modes();
    let mut out = HashSet::new();
    let mut unknown = Vec::new();
    for n in names {
        let key = n.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        if let Some((_, aliases)) = MODE_ALIASES.iter().find(|(m, _)| *m == key) {
            for a in *aliases {
                out.insert((*a).to_string());
            }
        } else if known.contains(&key) {
            out.insert(key);
        } else {
            unknown.push(key);
        }
    }
    if !unknown.is_empty() {
        unknown.sort();
        return Err(format!(
            "unknown {what}: {unknown:?}; available: {USER_MODES:?}"
        ));
    }
    Ok(out)
}

/// Raw edge-mode set for an include/exclude request. `None` = unrestricted.
pub fn resolve_allowed_modes(
    include: &[String],
    exclude: &[String],
) -> Result<Option<Vec<String>>, String> {
    let inc = expand(include, "modes_include")?;
    let exc = expand(exclude, "modes_exclude")?;
    let mut allowed: Vec<String>;
    if !inc.is_empty() {
        allowed = inc.difference(&exc).cloned().collect();
        if allowed.is_empty() {
            return Err("modes_exclude removed every requested mode".into());
        }
    } else if !exc.is_empty() {
        let mut set = all_raw_modes();
        for x in &exc {
            set.remove(x);
        }
        if set.is_empty() {
            return Err("modes_exclude removed every available mode".into());
        }
        set.insert("walk".into());
        allowed = set.into_iter().collect();
    } else {
        return Ok(None);
    }
    allowed.sort();
    Ok(Some(allowed))
}
