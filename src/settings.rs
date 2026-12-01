// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! How a track is picked, kept per track beside the score (`FILE.oxg`, the
//! Track tab's section, under `oxiguitar.picking`):
//!
//! ```json
//! {"picking": "fingerstyle"}
//! ```
//!
//! `picking` is `plectrum` or `fingerstyle`. Missing or unknown, it follows
//! the track's instrument ([`Picking::for_program`]), so a track nobody
//! set plays as its sound set was recorded.

use oxiguitar_plugin::serde_json::{Map, Value};

/// How a track's strings are struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picking {
    /// With a plectrum: down and up strokes.
    Plectrum,
    /// With the fingers: the thumb (p) down, the others (i, m, a) up.
    Fingerstyle,
}

impl Picking {
    /// Every way, in the order the section lists them, with its key in the
    /// settings and its name.
    pub const ALL: [(Picking, &'static str, &'static str); 2] = [
        (Picking::Fingerstyle, "fingerstyle", "Fingerstyle"),
        (Picking::Plectrum, "plectrum", "Plectrum"),
    ];

    /// The way a track of General MIDI program `program` is played when
    /// nobody chose: the fingers for the nylon guitar (24) and the
    /// fingered electric bass (33), whose sets are recorded so; a plectrum
    /// for everything else (Mateus, 30 Nov 2026).
    pub fn for_program(program: u8) -> Picking {
        match program {
            24 | 33 => Picking::Fingerstyle,
            _ => Picking::Plectrum,
        }
    }

    /// Its key in the settings.
    pub fn key(self) -> &'static str {
        Picking::ALL
            .iter()
            .find(|p| p.0 == self)
            .map_or("plectrum", |p| p.1)
    }

    /// The way with key `key`, if it is one.
    pub fn from_key(key: &str) -> Option<Picking> {
        Picking::ALL.iter().find(|p| p.1 == key).map(|p| p.0)
    }
}

/// The settings' key.
const KEY: &str = "picking";

/// A track's way of picking, from its settings `map`; `None` when it was
/// never chosen (or can't be read).
pub fn chosen(map: &Map<String, Value>) -> Option<Picking> {
    map.get(KEY)
        .and_then(Value::as_str)
        .and_then(Picking::from_key)
}

/// A track's way of picking, from its settings as JSON text
/// (`Perform::settings`), for a track of `program`.
pub fn of_track(settings: &str, program: u8) -> Picking {
    oxiguitar_plugin::serde_json::from_str::<Map<String, Value>>(settings)
        .ok()
        .and_then(|m| chosen(&m))
        .unwrap_or_else(|| Picking::for_program(program))
}

/// Takes the choice out of `map`, so the track follows its instrument
/// again; whatever else it holds stays.
pub fn forget(map: &mut Map<String, Value>) {
    map.remove(KEY);
}

/// Writes `picking` into `map`, keeping whatever else it holds.
pub fn write(map: &mut Map<String, Value>, picking: Picking) {
    map.insert(KEY.into(), Value::String(picking.key().into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_nobody_set_follows_its_instrument_and_a_choice_wins() {
        assert_eq!(of_track("{}", 24), Picking::Fingerstyle);
        assert_eq!(of_track("{}", 33), Picking::Fingerstyle);
        assert_eq!(of_track("{}", 25), Picking::Plectrum);
        assert_eq!(of_track("{}", 34), Picking::Plectrum);
        assert_eq!(of_track("not json", 29), Picking::Plectrum);
        assert_eq!(
            of_track(r#"{"picking": "plectrum"}"#, 24),
            Picking::Plectrum
        );
        assert_eq!(
            of_track(r#"{"picking": "fingerstyle"}"#, 30),
            Picking::Fingerstyle
        );
        assert_eq!(
            of_track(r#"{"picking": "banjo"}"#, 24),
            Picking::Fingerstyle
        );
        let mut map = Map::new();
        map.insert("other".into(), Value::Bool(true));
        write(&mut map, Picking::Fingerstyle);
        assert_eq!(chosen(&map), Some(Picking::Fingerstyle));
        assert_eq!(map.len(), 2);
    }
}
