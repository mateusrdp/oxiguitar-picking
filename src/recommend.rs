// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Tools > Recommend Picking Directions… (mateusrdp/oxiguitar-picking#5):
//! a stroke for every note of the caret's track, or of the selection, by a
//! strategy the window offers (`RecommendWindow` in `ui/picking.slint`).
//!
//! The strategies, as guitar teaching defines them:
//!
//! - **Alternate picking**: strict down, up, down, up, whatever string the
//!   next note is on; downstrokes on the beat and upstrokes off it, the hand
//!   swinging on through short rests. This is the pendulum the plugin
//!   already plays a plectrum track with (`perform`), so what it
//!   recommends is what was heard.
//! - **Inside picking** and **outside picking** (Mateus, 8 Dec 2026, after
//!   Dummies' "Inside and Outside Picking on the Guitar"): strict alternate
//!   picking whose changes of string are crossed from between the two
//!   strings (inside: down on the higher string, up on the lower) or from
//!   around them (outside: down on the lower, up on the higher). Strict
//!   alternation fixes every stroke of a phrase once its first is chosen,
//!   so each phrase starts with the stroke that makes most of its changes
//!   of string inside (or outside); where both make as many, it starts as
//!   the pendulum does.
//! - **Fingerstyle**: the thumb plays the bass strings down (the lower
//!   half, on instruments with five strings or more) and the fingers the
//!   rest up, as `perform` plays a fingerstyle track.
//!
//! "Higher" and "lower" are by pitch: string 1 is the highest. A strum
//! (a beat of several notes) is one stroke of the alternation; only changes
//! between single notes count as crossings. A phrase ends at a rest.
//!
//! The strokes go **per note** (Mateus: opposite directions on one beat
//! happen, as in hybrid picking's pinches), as this plugin's data on the
//! note, `{"stroke": "down"}`, kept in the song's `.oxg` file. The beat's
//! own pick stroke, which every format keeps, is written too when every
//! note it strikes agrees, and taken off when they don't. Notes that
//! aren't struck (tied on, or reached by a hammer-on, pull-off or legato
//! slide) get no stroke. The track's picking becomes Fingerstyle or
//! Plectrum to match. One change, one step to undo.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use oxiguitar_plugin::score::{Beat, BeatKind, NotePlace, Score, Slide, StrokeDirection};
use oxiguitar_plugin::serde_json::{Map, Value as Json, json};
use oxiguitar_plugin::{Error, Host, PlayedNote, Selection, Tool, Value};

use crate::calibration::Calibration;
use crate::perform::{Slot, Stroke, length, pendulum};
use crate::settings::{self, Picking};

/// The window's id in the manifest.
pub const WINDOW: &str = "recommend";

type Direction = StrokeDirection;

/// A way of choosing strokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// Down on the beat, up off it, through every change of string.
    Alternate,
    /// Strict alternation, changes of string crossed between the strings.
    Inside,
    /// Strict alternation, changes of string crossed around the strings.
    Outside,
    /// The thumb down on the bass strings, the fingers up.
    Fingerstyle,
}

impl Strategy {
    /// Every strategy: its key for automation and its name in the window.
    pub const ALL: [(Strategy, &'static str, &'static str); 4] = [
        (Strategy::Alternate, "alternate", "Alternate picking"),
        (Strategy::Inside, "inside", "Inside picking"),
        (Strategy::Outside, "outside", "Outside picking"),
        (Strategy::Fingerstyle, "fingerstyle", "Fingerstyle"),
    ];

    /// The strategy at `index` in the window's list.
    pub fn at(index: usize) -> Option<Strategy> {
        Strategy::ALL.get(index).map(|s| s.0)
    }

    fn index(self) -> usize {
        Strategy::ALL.iter().position(|s| s.0 == self).unwrap_or(0)
    }

    /// The strategy with key `key`.
    pub fn from_key(key: &str) -> Option<Strategy> {
        Strategy::ALL.iter().find(|s| s.1 == key).map(|s| s.0)
    }

    fn name(self) -> &'static str {
        Strategy::ALL[self.index()].2
    }

    /// The track's picking it goes with.
    pub fn picking(self) -> Picking {
        match self {
            Strategy::Fingerstyle => Picking::Fingerstyle,
            _ => Picking::Plectrum,
        }
    }
}

const KEY: &str = "stroke";

fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
    }
}

/// A note's own stroke, from this plugin's data on it.
pub fn stroke_of(data: &str) -> Option<Direction> {
    let map: Map<String, Json> = oxiguitar_plugin::serde_json::from_str(data).ok()?;
    match map.get(KEY)?.as_str()? {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        _ => None,
    }
}

/// The stroke this plugin kept on the note `played` was played from, in
/// `beat`.
pub fn played_stroke(beat: &Beat, played: &PlayedNote) -> Option<Direction> {
    beat.notes
        .iter()
        .find(|n| match n.place {
            NotePlace::Fretted { string, .. } => string == played.string,
            NotePlace::Pitched(p) => played.string == 0 && p.0 == played.key,
        })
        .and_then(|n| n.plugins.get(crate::ID))
        .and_then(|d| stroke_of(d))
}

fn data(d: Direction) -> String {
    json!({ KEY: match d {
        Direction::Down => "down",
        Direction::Up => "up",
    } })
    .to_string()
}

/// A beat's place: track, staff, bar, voice, beat.
type Place = [usize; 5];

/// What a selection takes of one track: a staff and a voice, or all of
/// them; from one (bar, beat) to another, both included.
struct Span {
    track: usize,
    staff: Option<usize>,
    voice: Option<usize>,
    from: (usize, usize),
    to: (usize, usize),
}

/// The lines the strokes are chosen along: one voice of one staff of one
/// track, its beats in order (bar, beat).
fn lines(score: &Score, selection: &Selection, selected: bool) -> Vec<Vec<Place>> {
    let i = |n: u32| n as usize;
    let mut spans: Vec<Span> = Vec::new();
    match (*selection, selected) {
        (
            Selection::Beats {
                track,
                staff,
                voice,
                from,
                to,
            },
            true,
        ) => spans.push(Span {
            track: i(track),
            staff: Some(i(staff)),
            voice: Some(i(voice)),
            from: (i(from.bar), i(from.beat)),
            to: (i(to.bar), i(to.beat)),
        }),
        (
            Selection::Caret {
                track,
                staff,
                voice,
                bar,
                beat,
                ..
            },
            true,
        ) => spans.push(Span {
            track: i(track),
            staff: Some(i(staff)),
            voice: Some(i(voice)),
            from: (i(bar), i(beat)),
            to: (i(bar), i(beat)),
        }),
        (
            Selection::Bars {
                first_track,
                last_track,
                first_bar,
                last_bar,
            },
            true,
        ) => {
            for t in i(first_track)..=i(last_track) {
                spans.push(Span {
                    track: t,
                    staff: None,
                    voice: None,
                    from: (i(first_bar), 0),
                    to: (i(last_bar), usize::MAX),
                });
            }
        }
        (s, false) => spans.push(Span {
            track: oxiguitar_plugin::automation::selected_track(s),
            staff: None,
            voice: None,
            from: (0, 0),
            to: (usize::MAX, usize::MAX),
        }),
    }
    let mut out = Vec::new();
    for Span {
        track: t,
        staff: only_staff,
        voice: only_voice,
        from,
        to,
    } in spans
    {
        let Some(track) = score.tracks.get(t) else {
            continue;
        };
        for (s, staff) in track.staves.iter().enumerate() {
            if only_staff.is_some_and(|o| o != s) {
                continue;
            }
            let voices = staff.bars.iter().map(|b| b.voices.len()).max().unwrap_or(0);
            for v in 0..voices {
                if only_voice.is_some_and(|o| o != v) {
                    continue;
                }
                let mut line = Vec::new();
                for (bar, b) in staff.bars.iter().enumerate() {
                    let Some(voice) = b.voices.get(v) else {
                        continue;
                    };
                    for beat in 0..voice.beats.len() {
                        if (bar, beat) >= from && (bar, beat) <= to {
                            line.push([t, s, bar, v, beat]);
                        }
                    }
                }
                if !line.is_empty() {
                    out.push(line);
                }
            }
        }
    }
    out
}

fn beat_at(score: &Score, [t, s, bar, v, b]: Place) -> Option<&Beat> {
    crate::marks::beat_at(score, [t, s, bar, v, b])
}

/// Where the beat at `place` starts in its bar, in whole notes: the
/// lengths of the beats before it in its voice (grace beats take none).
fn position(score: &Score, [t, s, bar, v, b]: Place) -> f64 {
    score
        .tracks
        .get(t)
        .and_then(|x| x.staves.get(s))
        .and_then(|x| x.bars.get(bar))
        .and_then(|x| x.voices.get(v))
        .map_or(0.0, |voice| {
            voice
                .beats
                .iter()
                .take(b)
                .filter(|beat| beat.grace.is_none())
                .map(|beat| length(&beat.duration))
                .sum()
        })
}

/// A struck note's string (0 for a note without one), as the line goes.
type Struck = (usize, u8);

/// The notes of the beats of `line` the hand strikes, beat by beat: not
/// tied on, nor reached by a hammer-on, pull-off or legato slide from the
/// note before on its string.
fn struck(score: &Score, line: &[Place]) -> Vec<Vec<Struck>> {
    let mut legato_from: Vec<u8> = Vec::new();
    let mut out = Vec::with_capacity(line.len());
    for place in line {
        let Some(beat) = beat_at(score, *place).filter(|b| b.kind == BeatKind::Notes) else {
            if beat_at(score, *place).is_some_and(|b| b.kind == BeatKind::Rest) {
                legato_from.clear();
            }
            out.push(Vec::new());
            continue;
        };
        let mut here = Vec::new();
        let mut next_legato = Vec::new();
        for (n, note) in beat.notes.iter().enumerate() {
            let string = match note.place {
                NotePlace::Fretted { string, .. } => string,
                NotePlace::Pitched(_) => 0,
            };
            if !note.tie && !legato_from.contains(&string) {
                here.push((n, string));
            }
            let legato = note.effects.hammer_pull || note.effects.slides.contains(&Slide::Legato);
            if legato {
                next_legato.push(string);
            }
        }
        legato_from = next_legato;
        out.push(here);
    }
    out
}

/// Each struck note's stroke along one line, by `strategy`; `strings` is
/// the line's staff's number of strings.
fn choose(
    score: &Score,
    line: &[Place],
    strategy: Strategy,
    strings: usize,
    calibration: &Calibration,
) -> Vec<Vec<(usize, Direction)>> {
    let struck = struck(score, line);
    if strategy == Strategy::Fingerstyle {
        let thumb = |string: u8| strings >= 5 && usize::from(string) > strings / 2;
        return struck
            .iter()
            .map(|notes| {
                notes
                    .iter()
                    .map(|&(n, string)| {
                        let d = if thumb(string) {
                            Direction::Down
                        } else {
                            Direction::Up
                        };
                        (n, d)
                    })
                    .collect()
            })
            .collect();
    }
    // The pendulum through the line's strokes: where each one falls in its
    // bar, counted from the bar's first beat even when the line starts
    // later (a selection).
    let mut strokes: Vec<Stroke> = Vec::new();
    let mut which: Vec<usize> = Vec::new();
    for (k, place) in line.iter().enumerate() {
        if struck[k].is_empty() {
            continue;
        }
        let Some(beat) = beat_at(score, *place) else {
            continue;
        };
        let len = if beat.grace.is_some() {
            0.0
        } else {
            length(&beat.duration)
        };
        let at = position(score, *place);
        strokes.push(Stroke {
            notes: Vec::new(),
            start: place[2] as f64 + at,
            slot: Some(Slot { at, len }),
            visit: u32::try_from(place[2]).unwrap_or(u32::MAX),
            staff: 0,
        });
        which.push(k);
    }
    let swung = pendulum(&strokes, &vec![None; strokes.len()], calibration.swing());
    let directions = match strategy {
        Strategy::Inside | Strategy::Outside => {
            // Phrases: runs of strokes with no rest between them.
            let rested = |j: usize| {
                (which[j - 1] + 1..which[j])
                    .any(|r| beat_at(score, line[r]).is_some_and(|b| b.kind == BeatKind::Rest))
            };
            let mut directions = Vec::with_capacity(which.len());
            let mut start = 0;
            while start < which.len() {
                let end = (start + 1..which.len())
                    .find(|&j| rested(j))
                    .unwrap_or(which.len());
                let first = phase(&struck, &which[start..end], strategy, swung[start]);
                directions.extend((start..end).map(|j| {
                    if (j - start) % 2 == 0 {
                        first
                    } else {
                        opposite(first)
                    }
                }));
                start = end;
            }
            directions
        }
        _ => swung,
    };
    let mut out: Vec<Vec<(usize, Direction)>> = vec![Vec::new(); line.len()];
    for (&k, d) in which.iter().zip(directions) {
        out[k] = struck[k].iter().map(|&(n, _)| (n, d)).collect();
    }
    out
}

/// The first stroke of `phrase` (indices into `struck`) for inside or
/// outside picking: strictly alternating from it, the most changes of
/// string between two single notes are crossed the way `strategy` wants.
/// Starting up turns every crossing the other way, so the count starting
/// down decides; a tie keeps `pendulum`, the pendulum's first stroke.
fn phase(
    struck: &[Vec<(usize, u8)>],
    phrase: &[usize],
    strategy: Strategy,
    pendulum: Direction,
) -> Direction {
    let single = |k: usize| match struck[k].as_slice() {
        [(_, string)] if *string > 0 => Some(*string),
        _ => None,
    };
    let (mut changes, mut inside) = (0usize, 0usize);
    for (i, pair) in phrase.windows(2).enumerate() {
        let (Some(from), Some(to)) = (single(pair[0]), single(pair[1])) else {
            continue;
        };
        if from == to {
            continue;
        }
        changes += 1;
        // Starting down, the stroke onto `to` (the (i + 1)th) is down when
        // even. Inside, the higher string (by pitch, the smaller number) is
        // picked down and the lower up: the pick stays between them.
        let to_down = (i + 1) % 2 == 0;
        if to_down == (to < from) {
            inside += 1;
        }
    }
    let wanted = match strategy {
        Strategy::Outside => changes - inside,
        _ => inside,
    };
    match (2 * wanted).cmp(&changes) {
        std::cmp::Ordering::Greater => Direction::Down,
        std::cmp::Ordering::Less => Direction::Up,
        std::cmp::Ordering::Equal => pendulum,
    }
}

/// What [`recommend`] did: notes given a stroke, and the tracks.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// How many notes got a stroke.
    pub notes: usize,
    /// The tracks it worked on, from 0.
    pub tracks: Vec<usize>,
}

/// Recommends strokes by `strategy` for the caret's track, or only what
/// `selection` covers when `selected`, into `score`.
pub fn recommend(
    score: &mut Score,
    selection: &Selection,
    selected: bool,
    strategy: Strategy,
    calibration: &Calibration,
) -> Done {
    let mut done = Done::default();
    for line in lines(score, selection, selected) {
        let Some(&[t, s, ..]) = line.first().map(|p| p.as_slice()) else {
            continue;
        };
        let strings = score
            .tracks
            .get(t)
            .and_then(|tr| tr.staves.get(s))
            .map_or(0, |st| st.tuning.len());
        let chosen = choose(score, &line, strategy, strings, calibration);
        for (place, notes) in line.iter().zip(chosen) {
            let Some(beat) = crate::marks::beat_at_mut(score, *place) else {
                continue;
            };
            if beat.kind != BeatKind::Notes {
                continue;
            }
            for note in &mut beat.notes {
                note.plugins.remove(crate::ID);
            }
            for &(n, d) in &notes {
                if let Some(note) = beat.notes.get_mut(n) {
                    note.plugins.insert(crate::ID.into(), data(d));
                }
            }
            let first = notes.first().map(|n| n.1);
            beat.effects.pick_stroke = first.filter(|f| notes.iter().all(|n| n.1 == *f));
            done.notes += notes.len();
        }
        if !done.tracks.contains(&t) {
            done.tracks.push(t);
        }
    }
    done
}

/// Recommends and writes: the strokes, as one change, then each track's
/// picking. The report the footer shows.
pub fn apply(
    host: &Host,
    selected: bool,
    strategy: Strategy,
    calibration: &Calibration,
) -> Result<String, Error> {
    let Some((revision, mut score)) = host.score()? else {
        return Ok("No score is open.".into());
    };
    let Some(selection) = host.selection()? else {
        return Ok("No score is open.".into());
    };
    let done = recommend(&mut score, &selection, selected, strategy, calibration);
    if done.notes == 0 {
        return Ok("Picking directions: no note there is struck.".into());
    }
    host.apply(revision, "Recommend Picking Directions", score)?;
    for &t in &done.tracks {
        let t = u32::try_from(t).unwrap_or(u32::MAX);
        let mut settings = host.track_settings(t)?;
        if settings::chosen(&settings) != Some(strategy.picking()) {
            settings::write(&mut settings, strategy.picking());
            host.set_track_settings_of(t, &settings)?;
        }
    }
    let tracks: Vec<String> = done.tracks.iter().map(|t| (t + 1).to_string()).collect();
    Ok(format!(
        "Picking directions: {} note(s) on track {}, by {}.",
        done.notes,
        tracks.join(", "),
        strategy.name().to_lowercase()
    ))
}

/// The window's choices while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// The strategy.
    pub strategy: Strategy,
    /// Only what is selected.
    pub selected: bool,
}

/// What the window shows for `choice`.
pub fn properties(choice: Choice) -> Vec<(String, Value)> {
    vec![
        (
            "strategies".into(),
            Value::List(
                Strategy::ALL
                    .iter()
                    .map(|s| Value::String(s.2.into()))
                    .collect(),
            ),
        ),
        (
            "strategy".into(),
            Value::Number(choice.strategy.index() as f64),
        ),
        ("selected-only".into(), Value::Bool(choice.selected)),
    ]
}

/// The tool, and the window it opens.
#[derive(Debug)]
pub struct RecommendTool {
    /// The host.
    pub host: Host,
    /// The calibration the song plays, for the pendulum's grid.
    pub calibrations: Arc<crate::window::Calibrations>,
    /// The window's choices while it is open.
    pub open: Mutex<Option<Choice>>,
}

impl RecommendTool {
    fn open(&self) -> MutexGuard<'_, Option<Choice>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A callback of the window but OK and Cancel.
    pub fn on(&self, callback: &str, args: &[Value]) -> Result<(), Error> {
        let mut open = self.open();
        let Some(choice) = open.as_mut() else {
            return Ok(());
        };
        match (callback, args.first()) {
            ("strategy-chosen", Some(Value::Number(i))) if *i >= 0.0 => {
                if let Some(s) = Strategy::at(*i as usize) {
                    choice.strategy = s;
                }
            }
            ("selected-toggled", Some(Value::Bool(b))) => choice.selected = *b,
            _ => {}
        }
        Ok(())
    }

    /// OK (`ok`) recommends with the window's choices; Cancel, or the
    /// window closed, forgets them. The report, when it ran.
    pub fn finish(&self, ok: bool) -> Result<Option<String>, Error> {
        let Some(choice) = self.open().take() else {
            return Ok(None);
        };
        if !ok {
            return Ok(None);
        }
        let calibration = self.calibrations.kept();
        apply(&self.host, choice.selected, choice.strategy, &calibration).map(Some)
    }
}

impl Tool for RecommendTool {
    /// From the Tools menu, the window, on the track's way of picking and
    /// "Selected only" when something is selected; run as told, the
    /// strokes at once (`crate::automation::recommend`).
    fn run(&self, options: Option<&Json>) -> Result<String, Error> {
        if let Some(options) = options {
            return crate::automation::recommend(&self.host, &self.calibrations.kept(), options);
        }
        let Some((_, score)) = self.host.score()? else {
            return Ok("No score is open.".into());
        };
        let Some(selection) = self.host.selection()? else {
            return Ok("No score is open.".into());
        };
        let t = oxiguitar_plugin::automation::selected_track(selection);
        let picking = score.tracks.get(t).map_or(Picking::Plectrum, |track| {
            let settings = self.host.track_settings(t as u32).unwrap_or_default();
            settings::chosen(&settings)
                .unwrap_or_else(|| Picking::for_program(track.instrument.midi_program))
        });
        let choice = Choice {
            strategy: match picking {
                Picking::Fingerstyle => Strategy::Fingerstyle,
                Picking::Plectrum => Strategy::Alternate,
            },
            selected: !matches!(selection, Selection::Caret { .. }),
        };
        *self.open() = Some(choice);
        let shown = self
            .host
            .set_view(WINDOW, properties(choice))
            .and_then(|()| self.host.show_view(WINDOW));
        if let Err(e) = shown {
            *self.open() = None;
            return Err(e);
        }
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use oxiguitar_plugin::Position;
    use oxiguitar_plugin::score::{
        Bar, Duration, Dynamic, MasterBar, Note, NoteValue, Staff, Track, Voice,
    };

    use super::*;

    fn note(string: u8) -> Note {
        Note {
            place: NotePlace::Fretted { string, fret: 5 },
            tie: false,
            dynamic: Dynamic::MF,
            effects: Default::default(),
            spelling: None,
            plugins: Default::default(),
        }
    }

    /// A beat of `value` with notes on `strings` (none: a rest).
    fn beat(value: NoteValue, strings: &[u8]) -> Beat {
        Beat {
            kind: if strings.is_empty() {
                BeatKind::Rest
            } else {
                BeatKind::Notes
            },
            duration: Duration {
                value,
                dots: 0,
                tuplets: Vec::new(),
            },
            notes: strings.iter().map(|&s| note(s)).collect(),
            ..Beat::default()
        }
    }

    /// One six-string track of these bars, each a list of beats.
    fn score(bars: Vec<Vec<Beat>>) -> Score {
        Score {
            master_bars: vec![MasterBar::default(); bars.len()],
            tracks: vec![Track {
                staves: vec![Staff {
                    tuning: [64, 59, 55, 50, 45, 40]
                        .iter()
                        .map(|&k| oxiguitar_plugin::score::Pitch(k))
                        .collect(),
                    bars: bars
                        .into_iter()
                        .map(|beats| Bar {
                            voices: vec![Voice { beats }],
                            ..Bar::default()
                        })
                        .collect(),
                    ..Staff::default()
                }],
                ..Track::default()
            }],
            ..Score::default()
        }
    }

    fn caret() -> Selection {
        Selection::Caret {
            track: 0,
            staff: 0,
            voice: 0,
            bar: 0,
            beat: 0,
            string: 1,
        }
    }

    /// Every note's stroke, beat by beat, as D, U or - (none), with the
    /// beat's own stroke after a colon.
    fn strokes(score: &Score) -> Vec<String> {
        let mut out = Vec::new();
        for bar in &score.tracks[0].staves[0].bars {
            for b in &bar.voices[0].beats {
                let mut s: String = b
                    .notes
                    .iter()
                    .map(
                        |n| match n.plugins.get(crate::ID).and_then(|d| stroke_of(d)) {
                            Some(Direction::Down) => 'D',
                            Some(Direction::Up) => 'U',
                            None => '-',
                        },
                    )
                    .collect();
                s.push(':');
                s.push(match b.effects.pick_stroke {
                    Some(Direction::Down) => 'D',
                    Some(Direction::Up) => 'U',
                    None => '-',
                });
                out.push(s);
            }
        }
        out
    }

    fn run(score: &mut Score, strategy: Strategy) -> Vec<String> {
        recommend(score, &caret(), false, strategy, &Calibration::default());
        strokes(score)
    }

    use NoteValue::{Eighth, Quarter, Sixteenth};

    /// Three notes a string up three strings, in sixteenths: the run that
    /// tells the strategies apart.
    fn three_a_string() -> Score {
        let b = |s| beat(Sixteenth, &[s]);
        score(vec![vec![
            b(5),
            b(5),
            b(5),
            b(4),
            b(4),
            b(4),
            b(3),
            b(3),
            b(3),
            beat(Sixteenth, &[]),
            beat(Eighth, &[]),
            beat(Quarter, &[]),
            beat(Quarter, &[]),
        ]])
    }

    #[test]
    fn alternate_picking_goes_down_on_the_beat_whatever_the_string() {
        let s = run(&mut three_a_string(), Strategy::Alternate);
        assert_eq!(
            s[..9],
            [
                "D:D", "U:U", "D:D", "U:U", "D:D", "U:U", "D:D", "U:U", "D:D"
            ]
        );
        // A rest has no stroke.
        assert_eq!(s[9], ":-");
    }

    /// The examples of Dummies' "Inside and Outside Picking on the
    /// Guitar": D (string 4) and G (string 3) in turn, in sixteenths.
    fn d_and_g(first: u8, second: u8) -> Score {
        let b = |s| beat(Sixteenth, &[s]);
        score(vec![vec![
            b(first),
            b(second),
            b(first),
            b(second),
            beat(Quarter, &[]),
            beat(Quarter, &[]),
            beat(Quarter, &[]),
        ]])
    }

    #[test]
    fn inside_picking_crosses_between_the_strings() {
        // G then D: down on G, up on D, the pick between the two.
        let s = run(&mut d_and_g(3, 4), Strategy::Inside);
        assert_eq!(s[..4], ["D:D", "U:U", "D:D", "U:U"]);
        // D then G: starting up keeps every crossing inside.
        let s = run(&mut d_and_g(4, 3), Strategy::Inside);
        assert_eq!(s[..4], ["U:U", "D:D", "U:U", "D:D"]);
        // Two notes a string up the strings: each new string starts down.
        let b = |st| beat(Sixteenth, &[st]);
        let mut up = score(vec![vec![b(5), b(5), b(4), b(4), b(3), b(3), b(2), b(2)]]);
        let s = run(&mut up, Strategy::Inside);
        assert_eq!(s, ["D:D", "U:U", "D:D", "U:U", "D:D", "U:U", "D:D", "U:U"]);
    }

    #[test]
    fn outside_picking_crosses_around_the_strings() {
        // D then G: down on D, up on G, the pick around the two.
        let s = run(&mut d_and_g(4, 3), Strategy::Outside);
        assert_eq!(s[..4], ["D:D", "U:U", "D:D", "U:U"]);
        let s = run(&mut d_and_g(3, 4), Strategy::Outside);
        assert_eq!(s[..4], ["U:U", "D:D", "U:U", "D:D"]);
    }

    #[test]
    fn inside_and_outside_picking_alternate_strictly_and_tie_to_the_pendulum() {
        // Three notes a string: one crossing goes each way whatever the
        // first stroke, so both start as the pendulum does, down on the
        // beat, and never pick twice the same way.
        for strategy in [Strategy::Inside, Strategy::Outside] {
            let s = run(&mut three_a_string(), strategy);
            assert_eq!(
                s[..9],
                [
                    "D:D", "U:U", "D:D", "U:U", "D:D", "U:U", "D:D", "U:U", "D:D"
                ]
            );
        }
        // A rest ends a phrase: the next one chooses its own first stroke.
        let b = |st| beat(Sixteenth, &[st]);
        let mut two = score(vec![vec![
            b(3),
            b(4),
            beat(Sixteenth, &[]),
            b(4),
            b(3),
            beat(Sixteenth, &[]),
            beat(Quarter, &[]),
            beat(Quarter, &[]),
            beat(Quarter, &[]),
        ]]);
        let s = run(&mut two, Strategy::Inside);
        assert_eq!(
            s,
            ["D:D", "U:U", ":-", "U:U", "D:D", ":-", ":-", ":-", ":-"]
        );
    }

    #[test]
    fn fingerstyle_plays_the_bass_down_and_the_treble_up_per_note() {
        let mut s = score(vec![vec![
            beat(Quarter, &[6, 3]),
            beat(Quarter, &[2, 1]),
            beat(Quarter, &[5]),
        ]]);
        let strokes = run(&mut s, Strategy::Fingerstyle);
        // A pinch: the thumb down and a finger up on one beat, so the beat
        // has no stroke of its own.
        assert_eq!(strokes, ["DU:-", "UU:U", "D:D"]);
    }

    #[test]
    fn a_strum_alternates_and_unstruck_notes_get_no_stroke() {
        let mut hammer = beat(Eighth, &[3]);
        hammer.notes[0].effects.hammer_pull = true;
        let mut tied = beat(Eighth, &[2]);
        tied.notes[0].tie = true;
        let mut s = score(vec![vec![
            beat(Eighth, &[6, 5, 4]),
            beat(Eighth, &[6, 5, 4]),
            hammer,
            beat(Eighth, &[3]),
            beat(Eighth, &[2]),
            tied,
            beat(Quarter, &[1]),
        ]]);
        let strokes = run(&mut s, Strategy::Alternate);
        assert_eq!(
            strokes,
            ["DDD:D", "UUU:U", "D:D", "-:-", "D:D", "-:-", "D:D"]
        );
    }

    #[test]
    fn selected_only_takes_the_selection_and_the_old_strokes_go() {
        let mut s = three_a_string();
        s.tracks[0].staves[0].bars[0].voices[0].beats[0]
            .effects
            .pick_stroke = Some(Direction::Up);
        let run = Selection::Beats {
            track: 0,
            staff: 0,
            voice: 0,
            from: Position { bar: 0, beat: 3 },
            to: Position { bar: 0, beat: 5 },
        };
        let done = recommend(
            &mut s,
            &run,
            true,
            Strategy::Alternate,
            &Calibration::default(),
        );
        assert_eq!(
            done,
            Done {
                notes: 3,
                tracks: vec![0]
            }
        );
        let got = strokes(&s);
        assert_eq!(got[0], "-:U");
        assert_eq!(got[3..6], ["U:U", "D:D", "U:U"]);
        assert_eq!(got[6], "-:-");
        // Run again on the whole track: every struck note, and the beat's
        // stroke as its notes agree.
        recommend(
            &mut s,
            &run,
            false,
            Strategy::Alternate,
            &Calibration::default(),
        );
        assert_eq!(strokes(&s)[0], "D:D");
    }

    #[test]
    fn a_stroke_set_by_hand_on_a_beat_takes_its_notes_own_off() {
        let mut s = score(vec![vec![beat(Quarter, &[6, 3])]]);
        run(&mut s, Strategy::Fingerstyle);
        assert_eq!(strokes(&s), ["DU:-"]);
        let place = [0, 0, 0, 0, 0];
        crate::marks::toggle(
            &mut s,
            &[place],
            0,
            crate::marks::Mark::Stroke(Direction::Up),
        );
        assert_eq!(strokes(&s), ["--:U"]);
        run(&mut s, Strategy::Fingerstyle);
        crate::automation::set(
            &mut s,
            &[place],
            &[],
            crate::marks::Mark::Stroke(Direction::Down),
            true,
        );
        assert_eq!(strokes(&s), ["--:D"]);
    }

    #[test]
    fn the_window_offers_the_four_strategies_and_follows_its_choices() {
        let p = properties(Choice {
            strategy: Strategy::Outside,
            selected: true,
        });
        assert_eq!(
            p[0].1,
            Value::List(
                [
                    "Alternate picking",
                    "Inside picking",
                    "Outside picking",
                    "Fingerstyle"
                ]
                .iter()
                .map(|s| Value::String((*s).into()))
                .collect()
            )
        );
        assert_eq!(p[1].1, Value::Number(2.0));
        assert_eq!(p[2].1, Value::Bool(true));
        let tool = RecommendTool {
            host: Host::detached(),
            calibrations: Arc::new(crate::window::Calibrations::default()),
            open: Mutex::new(None),
        };
        // Nothing open: nothing happens, and OK runs nothing.
        tool.on("strategy-chosen", &[Value::Number(3.0)]).unwrap();
        assert_eq!(tool.finish(true).unwrap(), None);
        *tool.open() = Some(Choice {
            strategy: Strategy::Alternate,
            selected: false,
        });
        tool.on("strategy-chosen", &[Value::Number(3.0)]).unwrap();
        tool.on("selected-toggled", &[Value::Bool(true)]).unwrap();
        tool.on("strategy-chosen", &[Value::Number(9.0)]).unwrap();
        assert_eq!(
            *tool.open(),
            Some(Choice {
                strategy: Strategy::Fingerstyle,
                selected: true
            })
        );
        assert_eq!(Strategy::Fingerstyle.picking(), Picking::Fingerstyle);
        assert_eq!(Strategy::from_key("inside"), Some(Strategy::Inside));
        // Cancel forgets them.
        assert_eq!(tool.finish(false).unwrap(), None);
        assert!(tool.open().is_none());
    }
}
