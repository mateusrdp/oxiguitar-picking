// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Automation (mateusrdp/oxiguitar-ai#26): what the picking tools, the
//! Track tab's section and the Picking… window do, run with options by
//! other plugins and the command line, without a window. Nothing runs
//! unless asked.
//!
//! - The six palette tools with options: the stroke or the finger on the
//!   beats `where` names (the core's way of naming places: the selection,
//!   or a track, bars, beats, a voice), a finger on the notes of
//!   `strings` (every note of those beats without it). `on` sets rather
//!   than switches: places already so are left alone, as the core's
//!   `palette` tool does.
//! - `track`, hidden: Plectrum or Fingerstyle on a track (or "auto", as
//!   its instrument has it), as the section sets it.
//! - Picking… with options: any of the window's knobs, or the defaults
//!   again, kept as its OK keeps them.
//! - Recommend Picking Directions… with options: the strokes by a
//!   strategy, as the window's OK writes them.
//!
//! Each change to the score is one step Undo takes back.

use oxiguitar_plugin::automation::{self, Where};
use oxiguitar_plugin::score::{BeatKind, NotePlace, Score};
use oxiguitar_plugin::serde_json::{Map, Value};
use oxiguitar_plugin::{Error, ErrorKind, Host, Tool};

use crate::calibration::{Calibration, knobs};
use crate::marks::{Mark, Place, beat_at, beat_at_mut};
use crate::settings::{self, Picking};
use crate::window::Calibrations;

fn invalid(why: impl Into<String>) -> Error {
    Error::new(ErrorKind::Invalid, why)
}

/// The options as an object holding only `keys`.
fn object<'a>(options: &'a Value, keys: &[&str]) -> Result<&'a Map<String, Value>, Error> {
    let Value::Object(map) = options else {
        return Err(invalid("the options are an object"));
    };
    match map.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(invalid(format!(
            "unknown option {k:?}; the options are {}",
            keys.join(", ")
        ))),
        None => Ok(map),
    }
}

/// Whether a note on `place` is one `strings` names (every note when
/// empty).
fn named(place: NotePlace, strings: &[u8]) -> bool {
    match place {
        NotePlace::Fretted { string, .. } => strings.is_empty() || strings.contains(&string),
        NotePlace::Pitched(_) => strings.is_empty(),
    }
}

/// Sets `mark` on (or off) at `places`, on the notes of `strings` for a
/// finger; how many beats or notes changed.
pub fn set(score: &mut Score, places: &[Place], strings: &[u8], mark: Mark, on: bool) -> usize {
    let mut changed = 0;
    for p in places {
        let Some(beat) = beat_at_mut(score, *p).filter(|b| b.kind == BeatKind::Notes) else {
            continue;
        };
        match mark {
            Mark::Stroke(d) => {
                let to = on.then_some(d);
                // Off takes this stroke off, never the other one.
                if (on || beat.effects.pick_stroke == Some(d)) && beat.effects.pick_stroke != to {
                    beat.effects.pick_stroke = to;
                    // Set by hand: the notes' own strokes go.
                    beat.notes
                        .iter_mut()
                        .for_each(|n| _ = n.plugins.remove(crate::ID));
                    changed += 1;
                }
            }
            Mark::Finger(f) => {
                for n in beat.notes.iter_mut().filter(|n| named(n.place, strings)) {
                    let to = on.then_some(f);
                    if (on || n.effects.right_finger == Some(f)) && n.effects.right_finger != to {
                        n.effects.right_finger = to;
                        changed += 1;
                    }
                }
            }
        }
    }
    changed
}

/// A palette tool run as told.
pub fn mark(host: &Host, mark: Mark, options: &Value) -> Result<String, Error> {
    let keys: &[&str] = match mark {
        Mark::Stroke(_) => &["where", "on"],
        Mark::Finger(_) => &["where", "on", "strings"],
    };
    let map = object(options, keys)?;
    let on = match map.get("on") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(invalid("\"on\" is true or false")),
    };
    let strings: Vec<u8> = match map.get("strings") {
        None => Vec::new(),
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.as_u64().filter(|s| (1..=12).contains(s)).map(|s| s as u8))
            .collect::<Option<_>>()
            .ok_or_else(|| invalid("\"strings\" is a list of strings, from 1, the highest"))?,
        Some(_) => return Err(invalid("\"strings\" is a list such as [1, 2]")),
    };
    let place = Where::of(map).map_err(invalid)?;
    let Some((revision, mut score)) = host.score()? else {
        return Err(invalid("no score is open"));
    };
    let places: Vec<Place> = place
        .beats(&score, host.selection()?)
        .map_err(invalid)?
        .into_iter()
        .map(|b| [b.track, b.staff, b.bar, b.voice, b.beat])
        .filter(|p| beat_at(&score, *p).is_some_and(|b| b.kind == BeatKind::Notes))
        .collect();
    if places.is_empty() {
        return Err(invalid("no beat with notes there"));
    }
    let changed = set(&mut score, &places, &strings, mark, on);
    if changed > 0 {
        host.apply(revision, mark.name(), score)?;
    }
    Ok(format!("{}: {changed} change(s).", mark.name()))
}

/// The tool `track`: Plectrum or Fingerstyle on tracks, as the section
/// sets it.
#[derive(Debug)]
pub struct TrackTool {
    /// The host.
    pub host: Host,
}

impl Tool for TrackTool {
    fn run(&self, options: Option<&Value>) -> Result<String, Error> {
        let map = object(
            options.ok_or_else(|| {
                invalid("track runs with options, such as {\"picking\": \"fingerstyle\"}")
            })?,
            &["track", "picking"],
        )?;
        let way = match map.get("picking").and_then(Value::as_str).map(str::trim) {
            Some("auto") => None,
            Some(key) => Some(Picking::from_key(key).ok_or_else(|| {
                invalid("\"picking\" is \"plectrum\", \"fingerstyle\" or \"auto\"")
            })?),
            None => {
                return Err(invalid(
                    "\"picking\" is \"plectrum\", \"fingerstyle\" or \"auto\"",
                ));
            }
        };
        let Some((_, score)) = self.host.score()? else {
            return Err(invalid("no score is open"));
        };
        let tracks = automation::tracks(&score, map.get("track"), self.host.selection()?)
            .map_err(invalid)?;
        let mut done = Vec::new();
        for t in tracks {
            let Some(track) = score.tracks.get(t) else {
                continue;
            };
            let mut settings = self.host.track_settings(t as u32)?;
            match way {
                Some(p) => settings::write(&mut settings, p),
                None => settings::forget(&mut settings),
            }
            self.host.set_track_settings_of(t as u32, &settings)?;
            let now = settings::chosen(&settings)
                .unwrap_or_else(|| Picking::for_program(track.instrument.midi_program));
            done.push(format!(
                "track {} {:?} {}",
                t + 1,
                track.name,
                Picking::ALL.iter().find(|w| w.0 == now).map_or("", |w| w.2)
            ));
        }
        Ok(format!("Picking: {}.", done.join("; ")))
    }
}

/// Picking… run as told: the knobs given, or every one back to its
/// default, kept in the plugin's settings.
pub fn calibrate(
    host: &Host,
    calibrations: &Calibrations,
    options: &Value,
) -> Result<String, Error> {
    let mut keys: Vec<&str> = knobs().map(|k| k.key).collect();
    keys.push("defaults");
    let map = object(options, &keys)?;
    if map.is_empty() {
        return Err(invalid(format!(
            "Picking needs a knob to set: {}",
            keys.join(", ")
        )));
    }
    let mut c = match map.get("defaults") {
        Some(Value::Bool(true)) => Calibration::default(),
        None | Some(Value::Bool(false)) => calibrations.kept(),
        Some(_) => return Err(invalid("\"defaults\" is true or false")),
    };
    for (i, k) in knobs().enumerate() {
        let Some(v) = map.get(k.key) else { continue };
        match v.as_f64() {
            Some(n) if (k.range.0..=k.range.1).contains(&n) => {
                c = c
                    .with(i, n)
                    .ok_or_else(|| invalid(format!("{:?} can't be set", k.key)))?;
            }
            _ => {
                return Err(invalid(format!(
                    "{:?} ({}) is {} to {}",
                    k.key, k.name, k.range.0, k.range.1
                )));
            }
        }
    }
    calibrations.keep(host, c)?;
    let set: Vec<String> = c
        .values()
        .filter(|(k, _)| map.contains_key(k.key) || map.contains_key("defaults"))
        .map(|(k, v)| format!("{} {}", k.name, k.shown(v)))
        .collect();
    Ok(format!("Picking: {}.", set.join(", ")))
}

/// Recommend Picking Directions… run as told: `strategy` (alternate,
/// inside, outside or fingerstyle) and `selected` (only the selection;
/// false by default, the caret's whole track).
pub fn recommend(
    host: &Host,
    calibration: &crate::calibration::Calibration,
    options: &Value,
) -> Result<String, Error> {
    let map = object(options, &["strategy", "selected"])?;
    let keys = || {
        crate::recommend::Strategy::ALL
            .iter()
            .map(|s| format!("{:?}", s.1))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let strategy = map
        .get("strategy")
        .and_then(Value::as_str)
        .and_then(|k| crate::recommend::Strategy::from_key(k.trim()))
        .ok_or_else(|| invalid(format!("\"strategy\" is one of {}", keys())))?;
    let selected = match map.get("selected") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(invalid("\"selected\" is true or false")),
    };
    crate::recommend::apply(host, selected, strategy, calibration)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiguitar_plugin::api::message::{HostAnswer, HostRequest};
    use oxiguitar_plugin::score::{Beat, Dynamic, MasterBar, Note, NoteEffects, StrokeDirection};
    use oxiguitar_plugin::serde_json::json;
    use oxiguitar_plugin::{HostServices, Selection};
    use std::sync::{Arc, Mutex};

    /// A core with a steel guitar "Lead" and a nylon guitar "Classical",
    /// one bar each: a chord on strings 2 and 3, then a note on string 1.
    struct Core {
        score: Mutex<Score>,
        tracks: Mutex<Vec<String>>,
        settings: Mutex<String>,
    }

    fn note(string: u8) -> Note {
        Note {
            place: NotePlace::Fretted { string, fret: 0 },
            tie: false,
            dynamic: Dynamic::MF,
            effects: NoteEffects::default(),
            spelling: None,
            plugins: Default::default(),
        }
    }

    fn song() -> Score {
        use oxiguitar_plugin::score::{Bar, Instrument, Staff, Track, Voice};
        let track = |name: &str, program: u8| Track {
            name: name.into(),
            instrument: Instrument {
                midi_program: program,
                percussion: false,
            },
            staves: vec![Staff {
                bars: vec![Bar {
                    voices: vec![Voice {
                        beats: vec![
                            Beat {
                                notes: vec![note(2), note(3)],
                                ..Beat::default()
                            },
                            Beat {
                                notes: vec![note(1)],
                                ..Beat::default()
                            },
                        ],
                    }],
                    ..Bar::default()
                }],
                ..Staff::default()
            }],
            ..Track::default()
        };
        Score {
            master_bars: vec![MasterBar::default()],
            tracks: vec![track("Lead", 25), track("Classical", 24)],
            ..Score::default()
        }
    }

    impl HostServices for Core {
        fn request(&self, request: HostRequest<'_>) -> Result<HostAnswer<'static>, Error> {
            Ok(match request {
                HostRequest::Score => HostAnswer::Score {
                    revision: 1,
                    score: Some(Box::new(self.score.lock().unwrap().clone())),
                },
                HostRequest::Apply { score, .. } => {
                    *self.score.lock().unwrap() = *score;
                    HostAnswer::Done
                }
                HostRequest::Selection => HostAnswer::Selection(Some(Selection::Caret {
                    track: 0,
                    staff: 0,
                    voice: 0,
                    bar: 0,
                    beat: 0,
                    string: 2,
                })),
                HostRequest::TrackSettings { track } => {
                    HostAnswer::TrackSettings(self.tracks.lock().unwrap()[track as usize].clone())
                }
                HostRequest::SetTrackSettingsOf { track, settings } => {
                    self.tracks.lock().unwrap()[track as usize] = settings;
                    HostAnswer::Done
                }
                HostRequest::Settings => {
                    HostAnswer::Settings(self.settings.lock().unwrap().clone())
                }
                HostRequest::SetSettings { json } => {
                    *self.settings.lock().unwrap() = json;
                    HostAnswer::Done
                }
                _ => return Err(Error::not_found("not here")),
            })
        }
    }

    fn host() -> (Host, Arc<Core>) {
        let core = Arc::new(Core {
            score: Mutex::new(song()),
            tracks: Mutex::new(vec!["{}".into(); 2]),
            settings: Mutex::new("{}".into()),
        });
        (Host::new(core.clone()), core)
    }

    fn beats(core: &Core, track: usize) -> Vec<Beat> {
        core.score.lock().unwrap().tracks[track].staves[0].bars[0].voices[0]
            .beats
            .clone()
    }

    #[test]
    fn strokes_and_fingers_are_set_where_asked_and_stay_set() {
        let (host, core) = host();
        let down = Mark::Stroke(StrokeDirection::Down);
        let report = mark(&host, down, &json!({"where": {"track": "Classical"}})).unwrap();
        assert_eq!(report, "Downward Pickstroke: 2 change(s).");
        assert!(
            beats(&core, 1)
                .iter()
                .all(|b| b.effects.pick_stroke == Some(StrokeDirection::Down))
        );
        // Asked again it stays on; off takes it off.
        let again = mark(&host, down, &json!({"where": {"track": 2}})).unwrap();
        assert_eq!(again, "Downward Pickstroke: 0 change(s).");
        mark(
            &host,
            down,
            &json!({"where": {"track": 2, "beats": 1}, "on": false}),
        )
        .unwrap();
        assert_eq!(beats(&core, 1)[0].effects.pick_stroke, None);
        // A finger on the notes of string 3 of the Lead's bar.
        mark(
            &host,
            Mark::Finger(2),
            &json!({"where": {"track": "lead"}, "strings": [3]}),
        )
        .unwrap();
        let b = beats(&core, 0);
        let fingers: Vec<Option<u8>> = b[0].notes.iter().map(|n| n.effects.right_finger).collect();
        assert_eq!(fingers, [None, Some(2)]);
        assert_eq!(b[1].notes[0].effects.right_finger, None);
        for (o, says) in [
            (json!({"strings": [0]}), "strings"),
            (json!({"on": "yes"}), "true or false"),
            (json!({"where": {"track": "Bass"}}), "no track is named"),
            (json!({"finger": 1}), "unknown option"),
        ] {
            let why = mark(&host, Mark::Finger(1), &o).unwrap_err().to_string();
            assert!(why.contains(says), "{o}: {why}");
        }
        assert!(mark(&host, down, &json!({"strings": [1]})).is_err());
    }

    #[test]
    fn a_tracks_picking_is_set_by_name_or_follows_its_instrument_again() {
        let (host, core) = host();
        let tool = TrackTool { host };
        let report = tool
            .run(Some(&json!({"track": "all", "picking": "fingerstyle"})))
            .unwrap();
        assert!(report.contains("\"Lead\" Fingerstyle"), "{report}");
        assert_eq!(
            core.tracks.lock().unwrap()[0],
            r#"{"picking":"fingerstyle"}"#
        );
        let report = tool
            .run(Some(&json!({"track": 2, "picking": "auto"})))
            .unwrap();
        assert!(report.contains("\"Classical\" Fingerstyle"), "{report}");
        assert_eq!(core.tracks.lock().unwrap()[1], "{}");
        assert!(tool.run(Some(&json!({"picking": "banjo"}))).is_err());
        assert!(tool.run(None).is_err());
    }

    #[test]
    fn the_knobs_are_set_as_the_window_keeps_them() {
        let (host, core) = host();
        let calibrations = Calibrations::new(&host);
        let report = calibrate(
            &host,
            &calibrations,
            &json!({"swing": 2, "upstroke_db": -3}),
        )
        .unwrap();
        assert!(report.contains("Upstroke level"), "{report}");
        assert_eq!(calibrations.kept().get("upstroke_db"), Some(-3.0));
        assert!(core.settings.lock().unwrap().contains("upstroke_db"));
        calibrate(&host, &calibrations, &json!({"defaults": true})).unwrap();
        assert_eq!(calibrations.kept(), Calibration::default());
        assert!(calibrate(&host, &calibrations, &json!({"tone_hz": 1})).is_err());
        assert!(calibrate(&host, &calibrations, &json!({})).is_err());
    }

    /// The manifest's schema of Picking… names every knob with its range.
    #[test]
    fn the_settings_schema_is_the_knobs() {
        let manifest: Value =
            oxiguitar_plugin::serde_json::from_str(include_str!("../manifest.json")).unwrap();
        let tool = manifest["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == crate::window::WINDOW)
            .unwrap();
        let properties = tool["options"]["properties"].as_object().unwrap();
        assert_eq!(properties.len(), knobs().count() + 1);
        for k in knobs() {
            let p = &properties[k.key];
            assert_eq!(
                (p["minimum"].as_f64(), p["maximum"].as_f64()),
                (Some(k.range.0), Some(k.range.1)),
                "{}",
                k.key
            );
        }
    }

    #[test]
    fn picking_directions_are_recommended_as_told() {
        let (host, core) = host();
        let c = crate::calibration::Calibration::default();
        let report = recommend(&host, &c, &json!({"strategy": "fingerstyle"})).unwrap();
        assert_eq!(
            report,
            "Picking directions: 3 note(s) on track 1, by fingerstyle."
        );
        assert!(core.tracks.lock().unwrap()[0].contains("fingerstyle"));
        // Without strings, every note is the fingers': up, so the beats
        // agree.
        let b = beats(&core, 0);
        assert_eq!(b[0].effects.pick_stroke, Some(StrokeDirection::Up));
        // Alternate: the track's picking becomes the plectrum.
        recommend(
            &host,
            &c,
            &json!({"strategy": "alternate", "selected": false}),
        )
        .unwrap();
        assert!(core.tracks.lock().unwrap()[0].contains("plectrum"));
        assert_eq!(
            beats(&core, 0)[0].effects.pick_stroke,
            Some(StrokeDirection::Down)
        );
        assert!(core.tracks.lock().unwrap()[1] == "{}");
        for (o, says) in [
            (json!({}), "\"strategy\" is one of"),
            (json!({"strategy": "economy"}), "\"strategy\" is one of"),
            (
                json!({"strategy": "inside", "selected": 1}),
                "true or false",
            ),
            (json!({"strategy": "inside", "where": 1}), "unknown option"),
        ] {
            let why = recommend(&host, &c, &o).unwrap_err().to_string();
            assert!(why.contains(says), "{o}: {why}");
        }
    }
}
