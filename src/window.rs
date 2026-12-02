// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The settings window (`PickingWindow` in `ui/picking.slint`), opened by
//! the tool Picking… in the Plugins menu: the numbers of
//! [`crate::calibration`], a slider each, under The hand and The sound.
//! Apply and OK keep them in the plugin's settings (settings.json, under
//! the plugin's id), which plays the song with them from then on; Cancel
//! forgets what wasn't applied; Defaults sets every slider back.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use oxiguitar_plugin::{Error, Host, Tool, Value};

use crate::calibration::{self, Calibration};

/// The window's id in the manifest.
pub const WINDOW: &str = "settings";

/// The calibration the song plays, and the one the open window edits.
#[derive(Debug, Default)]
pub struct Calibrations {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// As the settings have it.
    kept: Calibration,
    /// The window's, while it is open.
    draft: Option<Calibration>,
}

impl Calibrations {
    /// The calibrations, starting from the plugin's settings.
    pub fn new(host: &Host) -> Calibrations {
        let kept = Calibration::from_settings(&host.settings().unwrap_or_default());
        Calibrations {
            state: Mutex::new(State { kept, draft: None }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The calibration the song plays.
    pub fn kept(&self) -> Calibration {
        self.state().kept
    }

    /// Keeps `c` in the plugin's settings as the calibration the song
    /// plays. Saved, every track is played again with it, and instruments
    /// are prepared again, asking the service anew.
    pub fn keep(&self, host: &Host, c: Calibration) -> Result<(), Error> {
        if c == self.kept() {
            return Ok(());
        }
        let mut map = host.settings().unwrap_or_default();
        c.write(&mut map);
        host.set_settings(&map)?;
        self.state().kept = c;
        Ok(())
    }
}

/// One slider's row, as the window's `Knob` struct.
fn row(index: usize, knob: &calibration::Knob, value: f64) -> Value {
    let number = Value::Number;
    Value::Struct(vec![
        ("index".into(), number(index as f64)),
        ("title".into(), Value::String(knob.name.into())),
        ("value".into(), number(value)),
        ("minimum".into(), number(knob.range.0)),
        ("maximum".into(), number(knob.range.1)),
        ("step".into(), number(knob.step)),
        ("shown".into(), Value::String(knob.shown(value))),
    ])
}

/// What the window shows for `c`, with `applied` the one the song plays.
pub fn properties(c: &Calibration, applied: &Calibration) -> Vec<(String, Value)> {
    let rows: Vec<Value> = c
        .values()
        .enumerate()
        .map(|(i, (k, v))| row(i, k, v))
        .collect();
    let (hand, sound) = rows.split_at(calibration::HAND.len());
    vec![
        ("hand".into(), Value::List(hand.to_vec())),
        ("sound".into(), Value::List(sound.to_vec())),
        (
            "can-reset".into(),
            Value::Bool(*c != Calibration::default()),
        ),
        ("can-apply".into(), Value::Bool(c != applied)),
    ]
}

/// What a callback makes of `c`; `None` for one it doesn't know or
/// without its values.
pub fn change(c: &Calibration, callback: &str, args: &[Value]) -> Option<Calibration> {
    let number = |i: usize| match args.get(i) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    };
    match callback {
        "slid" => c.with(number(0)?.max(0.0) as usize, number(1)?),
        "defaults" => Some(Calibration::default()),
        _ => None,
    }
}

/// The tool that opens the window.
#[derive(Debug)]
pub struct SettingsTool {
    /// The host.
    pub host: Host,
    /// The calibrations it edits.
    pub calibrations: Arc<Calibrations>,
}

impl Tool for SettingsTool {
    /// From its menu, the window; run as told, the knobs given
    /// (`crate::automation::calibrate`).
    fn run(&self, options: Option<&oxiguitar_plugin::serde_json::Value>) -> Result<String, Error> {
        if let Some(options) = options {
            return crate::automation::calibrate(&self.host, &self.calibrations, options);
        }
        let kept = {
            let mut s = self.calibrations.state();
            s.draft = Some(s.kept);
            s.kept
        };
        self.host.set_view(WINDOW, properties(&kept, &kept))?;
        self.host.show_view(WINDOW)?;
        Ok(String::new())
    }
}

impl SettingsTool {
    /// A callback of the window but OK, Apply and Cancel.
    pub fn on(&self, callback: &str, args: &[Value]) -> Result<(), Error> {
        let (now, kept) = {
            let mut s = self.calibrations.state();
            let Some(draft) = s.draft else {
                return Ok(());
            };
            match change(&draft, callback, args) {
                Some(now) => s.draft = Some(now),
                None => return Ok(()),
            }
            (s.draft.unwrap_or(draft), s.kept)
        };
        self.host.set_view(WINDOW, properties(&now, &kept))
    }

    /// Apply (`close` false) or OK (`close` true) keeps the window's
    /// calibration in settings.json; Cancel, or the window closed, forgets
    /// what wasn't applied (`keep` false). Whether the window should close.
    pub fn finish(&self, keep: bool, close: bool) -> Result<(), Error> {
        let draft = {
            let mut s = self.calibrations.state();
            if close { s.draft.take() } else { s.draft }
        };
        let Some(draft) = draft else {
            return Ok(());
        };
        if keep {
            self.calibrations.keep(&self.host, draft)?;
        }
        if !close {
            self.host.set_view(WINDOW, properties(&draft, &draft))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(p: &'a [(String, Value)], name: &str) -> &'a Value {
        &p.iter().find(|(n, _)| n == name).unwrap().1
    }

    #[test]
    fn the_window_lists_the_hand_and_the_sound_and_its_sliders_set_them() {
        let d = Calibration::default();
        let p = properties(&d, &d);
        let Value::List(hand) = get(&p, "hand") else {
            panic!("hand")
        };
        let Value::List(sound) = get(&p, "sound") else {
            panic!("sound")
        };
        assert_eq!((hand.len(), sound.len()), (2, 12));
        assert_eq!(get(&p, "can-reset"), &Value::Bool(false));
        assert_eq!(get(&p, "can-apply"), &Value::Bool(false));
        // The sound's first row is knob 2.
        let Value::Struct(first) = &sound[0] else {
            panic!("a row")
        };
        assert!(first.contains(&("index".into(), Value::Number(2.0))));
        let c = change(&d, "slid", &[Value::Number(2.0), Value::Number(-3.0)]).unwrap();
        assert_eq!(c.get("upstroke_db"), Some(-3.0));
        let p = properties(&c, &d);
        assert_eq!(get(&p, "can-reset"), &Value::Bool(true));
        assert_eq!(get(&p, "can-apply"), &Value::Bool(true));
        assert_eq!(change(&c, "defaults", &[]), Some(d));
        assert_eq!(
            change(&c, "slid", &[Value::Number(99.0), Value::Number(1.0)]),
            None
        );
        assert_eq!(change(&c, "other", &[]), None);
    }

    #[test]
    fn cancel_forgets_what_was_not_applied() {
        let host = Host::detached();
        let tool = SettingsTool {
            calibrations: Arc::new(Calibrations::new(&host)),
            host,
        };
        tool.calibrations.state().draft = Some(Calibration::default());
        tool.on("slid", &[Value::Number(1.0), Value::Number(20.0)])
            .unwrap_or_default();
        let draft = tool.calibrations.state().draft;
        assert_eq!(draft.and_then(|c| c.get("ringing_ms")), Some(20.0));
        tool.finish(false, true).unwrap();
        assert!(tool.calibrations.state().draft.is_none());
        assert_eq!(tool.calibrations.kept(), Calibration::default());
    }
}
