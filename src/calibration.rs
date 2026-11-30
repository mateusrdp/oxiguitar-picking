// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The numbers the picking is most sensitive to, set in Plugins >
//! Picking… so they can be tuned by ear without building the plugin again.
//! Kept in the plugin's settings, under `calibration`:
//!
//! ```json
//! {"calibration": {"swing": 1, "ringing_ms": 5, "upstroke_db": -1.5}}
//! ```
//!
//! A value missing, unreadable or out of its range is its default.
//!
//! - **The hand** is this plugin's own: the pendulum's coarsest grid and
//!   how long before a stroke a note may end and still ring into it.
//! - **The sound** is the instrument's: the plugin hands it over through
//!   its `picking-sound` service ([`Calibration::sound_json`]), which the
//!   MIDI plugin asks for whenever it gets ready to play. An instrument
//!   without it, or a picking plugin missing, plays its own defaults,
//!   which are these.

use oxiguitar_plugin::serde_json::{Map, Number, Value};

/// How a knob's value reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// The pendulum's grid: 0 a quarter, 1 an eighth, 2 a sixteenth.
    Grid,
    /// Milliseconds.
    Ms,
    /// Decibels.
    Db,
    /// Hertz.
    Hz,
    /// Harmonics of the note.
    Harmonic,
}

/// One number to tune.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knob {
    /// Its key in the settings and the service's answer.
    pub key: &'static str,
    /// Its name in the window.
    pub name: &'static str,
    /// Its value until set.
    pub default: f64,
    /// Its range.
    pub range: (f64, f64),
    /// Its step.
    pub step: f64,
    /// How it reads.
    pub unit: Unit,
}

const fn knob(
    key: &'static str,
    name: &'static str,
    default: f64,
    range: (f64, f64),
    step: f64,
    unit: Unit,
) -> Knob {
    Knob {
        key,
        name,
        default,
        range,
        step,
        unit,
    }
}

/// The hand's knobs (this plugin's `perform`).
pub const HAND: [Knob; 2] = [
    knob("swing", "Coarsest swing", 1.0, (0.0, 2.0), 1.0, Unit::Grid),
    knob(
        "ringing_ms",
        "Still ringing within",
        5.0,
        (0.0, 50.0),
        1.0,
        Unit::Ms,
    ),
];

/// The sound's knobs (the instrument's, through the `picking-sound`
/// service). Their defaults are the MIDI plugin's own.
pub const SOUND: [Knob; 12] = [
    knob(
        "upstroke_db",
        "Upstroke level",
        -1.5,
        (-6.0, 0.0),
        0.1,
        Unit::Db,
    ),
    knob(
        "upstroke_onset_ms",
        "Upstroke onset",
        1.5,
        (0.0, 10.0),
        0.1,
        Unit::Ms,
    ),
    knob(
        "finger_onset_ms",
        "Finger onset",
        2.5,
        (0.0, 10.0),
        0.1,
        Unit::Ms,
    ),
    knob(
        "thumb_onset_ms",
        "Thumb onset",
        4.0,
        (0.0, 10.0),
        0.1,
        Unit::Ms,
    ),
    knob(
        "tone_hz",
        "Tone from",
        2500.0,
        (1000.0, 8000.0),
        100.0,
        Unit::Hz,
    ),
    knob(
        "plectrum_lift_db",
        "Plectrum lift",
        4.0,
        (0.0, 12.0),
        0.5,
        Unit::Db,
    ),
    knob(
        "restrike_pick_db",
        "Pick's tick",
        -12.0,
        (-40.0, 0.0),
        0.5,
        Unit::Db,
    ),
    knob(
        "restrike_finger_db",
        "Finger's tick",
        -20.0,
        (-40.0, 0.0),
        0.5,
        Unit::Db,
    ),
    knob("tick_ms", "Tick's fall", 0.8, (0.2, 5.0), 0.1, Unit::Ms),
    knob(
        "tick_harmonic",
        "Tick's pitch",
        8.0,
        (2.0, 16.0),
        1.0,
        Unit::Harmonic,
    ),
    knob("glide_db", "Glide level", -0.5, (-6.0, 0.0), 0.1, Unit::Db),
    knob(
        "glide_onset_ms",
        "Glide onset",
        1.0,
        (0.0, 10.0),
        0.1,
        Unit::Ms,
    ),
];

/// Every knob: the hand's, then the sound's.
pub fn knobs() -> impl Iterator<Item = &'static Knob> {
    HAND.iter().chain(&SOUND)
}

/// How many knobs there are.
pub const COUNT: usize = HAND.len() + SOUND.len();

/// The settings' key.
const KEY: &str = "calibration";

impl Knob {
    /// `value` in range, on a step.
    pub fn snap(&self, value: f64) -> f64 {
        let v = value.clamp(self.range.0, self.range.1);
        let steps = ((v - self.range.0) / self.step).round();
        // Rounded to a millionth, so a tenth's step reads back exactly.
        let snapped = ((self.range.0 + steps * self.step) * 1e6).round() / 1e6;
        snapped.clamp(self.range.0, self.range.1)
    }

    /// `value` as the window shows it: "−1.5 dB", "2.5 kHz", "Eighth".
    pub fn shown(&self, value: f64) -> String {
        match self.unit {
            Unit::Grid => ["Quarter", "Eighth", "Sixteenth"]
                .get(value.round() as usize)
                .copied()
                .unwrap_or("Eighth")
                .to_owned(),
            Unit::Ms => format!("{value:.1} ms"),
            Unit::Db => format!("{value:.1} dB").replace('-', "\u{2212}"),
            Unit::Hz if value >= 1000.0 => format!("{:.1} kHz", value / 1000.0),
            Unit::Hz => format!("{value:.0} Hz"),
            Unit::Harmonic => format!("\u{d7}{value:.0}"),
        }
    }
}

/// Every knob's value, in the order of [`knobs`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration([f64; COUNT]);

impl Default for Calibration {
    fn default() -> Self {
        let mut values = [0.0; COUNT];
        for (v, k) in values.iter_mut().zip(knobs()) {
            *v = k.default;
        }
        Calibration(values)
    }
}

impl Calibration {
    /// From the plugin's settings `map`; what can't be read is the
    /// default.
    pub fn from_settings(map: &Map<String, Value>) -> Calibration {
        let mut c = Calibration::default();
        let Some(kept) = map.get(KEY).and_then(Value::as_object) else {
            return c;
        };
        for (i, k) in knobs().enumerate() {
            if let Some(v) = kept.get(k.key).and_then(Value::as_f64)
                && v.is_finite()
                && (k.range.0..=k.range.1).contains(&v)
            {
                c.0[i] = k.snap(v);
            }
        }
        c
    }

    /// Writes it into the plugin's settings `map`, keeping the rest.
    pub fn write(&self, map: &mut Map<String, Value>) {
        map.insert(KEY.into(), Value::Object(self.object(knobs())));
    }

    /// The values of `knobs` as a JSON object.
    fn object<'a>(&self, knobs: impl Iterator<Item = &'a Knob>) -> Map<String, Value> {
        knobs
            .filter_map(|k| {
                let n = Number::from_f64(self.get(k.key)?)?;
                Some((k.key.to_owned(), Value::Number(n)))
            })
            .collect()
    }

    /// The value of the knob `key`.
    pub fn get(&self, key: &str) -> Option<f64> {
        knobs().position(|k| k.key == key).map(|i| self.0[i])
    }

    /// The knob at `index` (of [`knobs`]) set to `value`, snapped; `None`
    /// when there is no such knob or the value isn't a number.
    pub fn with(&self, index: usize, value: f64) -> Option<Calibration> {
        let k = knobs().nth(index)?;
        if !value.is_finite() {
            return None;
        }
        let mut c = *self;
        c.0[index] = k.snap(value);
        Some(c)
    }

    /// Every knob and its value, in order.
    pub fn values(&self) -> impl Iterator<Item = (&'static Knob, f64)> + '_ {
        knobs().zip(self.0.iter().copied())
    }

    /// The pendulum's coarsest grid, in whole notes.
    pub fn swing(&self) -> f64 {
        match self.0[0].round() as i64 {
            0 => 0.25,
            2 => 1.0 / 16.0,
            _ => 0.125,
        }
    }

    /// How long before a stroke a note may end and still ring into it, in
    /// seconds.
    pub fn ringing(&self) -> f64 {
        self.0[1] / 1000.0
    }

    /// The sound's knobs as the `picking-sound` service answers them: a
    /// JSON object of their keys and values.
    pub fn sound_json(&self) -> Vec<u8> {
        Value::Object(self.object(SOUND.iter()))
            .to_string()
            .into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_or_unreadable_values_are_the_defaults_and_others_read_back() {
        let d = Calibration::default();
        assert_eq!(d.swing(), 0.125);
        assert_eq!(d.ringing(), 0.005);
        assert_eq!(Calibration::from_settings(&Map::new()), d);
        let mut map = Map::new();
        map.insert(
            "calibration".into(),
            oxiguitar_plugin::serde_json::json!({
                "swing": 2, "ringing_ms": 500, "upstroke_db": -3.04, "tick_ms": "x"
            }),
        );
        let c = Calibration::from_settings(&map);
        assert_eq!(c.swing(), 1.0 / 16.0);
        assert_eq!(c.ringing(), 0.005, "out of range: the default");
        assert_eq!(c.get("upstroke_db"), Some(-3.0), "on a step");
        assert_eq!(c.get("tick_ms"), Some(0.8));
        let mut back = Map::new();
        back.insert("other".into(), Value::Bool(true));
        c.write(&mut back);
        assert_eq!(Calibration::from_settings(&back), c);
        assert_eq!(back.len(), 2);
    }

    #[test]
    fn a_knob_snaps_to_its_range_and_step_and_reads_in_its_unit() {
        let c = Calibration::default();
        let tone = knobs().position(|k| k.key == "tone_hz").unwrap();
        let c = c.with(tone, 12_345.0).unwrap();
        assert_eq!(c.get("tone_hz"), Some(8000.0));
        assert!(c.with(tone, f64::NAN).is_none());
        assert!(c.with(COUNT, 1.0).is_none());
        let shown: Vec<String> = Calibration::default()
            .values()
            .map(|(k, v)| k.shown(v))
            .collect();
        assert_eq!(shown[0], "Eighth");
        assert_eq!(shown[1], "5.0 ms");
        assert_eq!(shown[2], "\u{2212}1.5 dB");
        assert_eq!(shown[6], "2.5 kHz");
        assert_eq!(shown[11], "\u{d7}8");
    }

    #[test]
    fn the_service_answers_the_sound_knobs_only() {
        let json: Map<String, Value> =
            oxiguitar_plugin::serde_json::from_slice(&Calibration::default().sound_json()).unwrap();
        assert_eq!(json.len(), SOUND.len());
        assert_eq!(json["upstroke_db"], -1.5);
        assert_eq!(json["tick_harmonic"], 8.0);
        assert!(!json.contains_key("swing"));
        // Every default is on its own range and step.
        for k in knobs() {
            assert_eq!(k.snap(k.default), k.default, "{}", k.key);
        }
    }
}
