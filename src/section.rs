// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The Track tab's section "Picking", for fretted and fretless tracks: one
//! choice, Fingerstyle or Plectrum, with no caption (mateusrdp/oxiguitar#353:
//! the section's title says it). Drawn by `ui/picking.slint`; this side sets
//! its properties and changes the track's settings when a choice is made.

use std::sync::Mutex;

use oxiguitar_plugin::serde_json::{Map, Value as Json};
use oxiguitar_plugin::{Error, Host, TrackView, Ui, Value};

use crate::SECTION;
use crate::settings::{self, Picking};

/// The section's properties for a track picked `picking`.
pub fn properties(picking: Picking) -> Vec<(String, Value)> {
    vec![
        (
            "ways".into(),
            Value::List(
                Picking::ALL
                    .iter()
                    .map(|p| Value::String(p.2.into()))
                    .collect(),
            ),
        ),
        (
            "way".into(),
            Value::Number(
                Picking::ALL
                    .iter()
                    .position(|p| p.0 == picking)
                    .unwrap_or(0) as f64,
            ),
        ),
    ]
}

/// The way the section's callback `callback` with `args` chose, if it
/// chose one.
pub fn chosen(callback: &str, args: &[Value]) -> Option<Picking> {
    if callback != "way-chosen" {
        return None;
    }
    match args.first() {
        Some(Value::Number(n)) if *n >= 0.0 => Picking::ALL.get(*n as usize).map(|p| p.0),
        _ => None,
    }
}

/// The section's side in the plugin: the track's settings as the Track tab
/// holds them.
#[derive(Debug)]
pub struct Section {
    host: Host,
    settings: Mutex<Map<String, Json>>,
}

impl Section {
    /// The section, talking to OxiGuitar through `host`.
    pub fn new(host: Host) -> Section {
        Section {
            host,
            settings: Mutex::new(Map::new()),
        }
    }

    /// The way a track nobody set is picked, from its instrument in the open
    /// score.
    fn unset(&self, track: Option<&TrackView>) -> Picking {
        let program = track.and_then(|t| {
            let (_, score) = self.host.score().ok()??;
            let track = score.tracks.get(t.track.index as usize)?;
            Some(track.instrument.midi_program)
        });
        program.map_or(Picking::Plectrum, Picking::for_program)
    }
}

impl Ui for Section {
    fn shown(&self, view: &str, track: Option<&TrackView>) -> Result<(), Error> {
        if view != SECTION {
            return Ok(());
        }
        let settings: Map<String, Json> = track
            .and_then(|t| oxiguitar_plugin::serde_json::from_str(&t.settings).ok())
            .unwrap_or_default();
        let picking = settings::chosen(&settings).unwrap_or_else(|| self.unset(track));
        *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings;
        self.host.set_view(SECTION, properties(picking))
    }

    fn callback(&self, view: &str, callback: &str, args: Vec<Value>) -> Result<(), Error> {
        let Some(picking) = chosen(callback, &args).filter(|_| view == SECTION) else {
            return Ok(());
        };
        let settings = {
            let mut settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            settings::write(&mut settings, picking);
            settings.clone()
        };
        self.host.set_track_settings(SECTION, &settings)?;
        self.host.set_view(SECTION, properties(picking))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_lists_both_ways_and_picks_one() {
        let p = properties(Picking::Plectrum);
        assert_eq!(
            p[0].1,
            Value::List(vec![
                Value::String("Fingerstyle".into()),
                Value::String("Plectrum".into())
            ])
        );
        assert_eq!(p[1].1, Value::Number(1.0));
        assert_eq!(
            chosen("way-chosen", &[Value::Number(0.0)]),
            Some(Picking::Fingerstyle)
        );
        assert_eq!(chosen("way-chosen", &[Value::Number(2.0)]), None);
        assert_eq!(chosen("other", &[Value::Number(0.0)]), None);
    }
}
