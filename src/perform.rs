// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! How the picking hand plays a track (docs/design.md): which way each
//! note is struck, with which finger, and whether the stroke lands on a
//! ringing string or carries on from another. The answer goes to the
//! instrument as the notes' flags (`realtime::flags`, interface 3.1); the
//! notes are otherwise left as they are.
//!
//! What the score writes always wins (the timeline has already put it in
//! the flags: pick strokes, brushes, tremolo picking, rasgueados and
//! right-hand fingers), and so does a note's own stroke, kept by Recommend
//! Picking Directions… (`recommend`), over its beat's. For the rest:
//!
//! - **Plectrum**: the hand swings like a pendulum, down on the beat. In
//!   each quarter note, on the grid of the shortest note that starts in it
//!   (an eighth at the coarsest by default, as the hand keeps moving
//!   between quarter notes), notes on the even steps are downstrokes and
//!   notes on the odd steps upstrokes. Eighths and sixteenths alternate, a gallop is played
//!   down, down-up, quarter notes all down; through a run of triplets the
//!   hand keeps alternating from one beat to the next. A note off that
//!   grid goes against the stroke before it.
//! - **Fingerstyle**: p plays down, i, m and a up (Mateus, in the issue).
//!   The thumb takes the lower half of the strings (on instruments with
//!   five or more), the fingers the rest: one treble note alternates i
//!   and m with the note before, two take i and m, three i, m and a,
//!   lowest first, and any more go to the thumb.
//! - **Restrike and glide**: a stroke that keeps the direction of the one
//!   just before it lands on its string, still ringing (RESTRIKE,
//!   percussive), or carries on from another string (GLIDE, smoother). The
//!   same holds for fingers, by their direction (Mateus, 30 Nov 2026). A
//!   note still rings if it ends at most 5 ms (by default) before.
//!
//! The coarsest grid and the 5 ms are set in Plugins > Picking…
//! (`calibration`).

use std::collections::HashMap;

use oxiguitar_plugin::api::realtime::{attack, flags};
use oxiguitar_plugin::score::{Duration, NoteValue, StrokeDirection};
use oxiguitar_plugin::{InstrumentClass, Perform, PlayedNote};

use crate::calibration::Calibration;
use crate::settings::{self, Picking};

/// Down or up.
type Direction = StrokeDirection;

/// The span the pendulum restarts down in, in whole notes: a quarter.
const PULSE: f64 = 1.0 / 4.0;

/// A beat's length in whole notes.
pub fn length(d: &Duration) -> f64 {
    let base = match d.value {
        NoteValue::DoubleWhole => 2.0,
        NoteValue::Whole => 1.0,
        NoteValue::Half => 0.5,
        NoteValue::Quarter => 0.25,
        NoteValue::Eighth => 0.125,
        NoteValue::Sixteenth => 1.0 / 16.0,
        NoteValue::ThirtySecond => 1.0 / 32.0,
        NoteValue::SixtyFourth => 1.0 / 64.0,
        NoteValue::OneTwentyEighth => 1.0 / 128.0,
        NoteValue::TwoFiftySixth => 1.0 / 256.0,
    };
    let dotted =
        (0..i32::from(d.dots)).fold((base, base), |(sum, add), _| (sum + add / 2.0, add / 2.0));
    d.tuplets
        .iter()
        .filter(|t| t.notes > 0)
        .fold(dotted.0, |len, t| {
            len * f64::from(t.in_time_of) / f64::from(t.notes)
        })
}

/// Where a beat starts in its bar, and how long it lasts, in whole notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slot {
    pub(crate) at: f64,
    pub(crate) len: f64,
}

/// Every beat's slot, by (staff, bar, voice, beat), from the track's beats
/// (every one of them, with `performs_every_beat`).
fn slots(track: &Perform) -> HashMap<(u32, u32, u32, u32), Slot> {
    let mut lengths: HashMap<(u32, u32, u32), Vec<(u32, f64)>> = HashMap::new();
    for b in &track.beats {
        lengths
            .entry((b.staff, b.bar, b.voice))
            .or_default()
            .push((b.beat, length(&b.content.duration)));
    }
    let mut out = HashMap::new();
    for ((staff, bar, voice), mut beats) in lengths {
        // A bar played twice gives its beats twice.
        beats.sort_by_key(|b| b.0);
        beats.dedup_by_key(|b| b.0);
        let mut at = 0.0;
        for (beat, len) in beats {
            out.insert((staff, bar, voice, beat), Slot { at, len });
            at += len;
        }
    }
    out
}

/// The notes the hand strikes at once: on one staff, in one visit of a
/// bar, at one place in it (all voices).
#[derive(Debug)]
pub(crate) struct Stroke {
    /// The notes, as indices into the track's.
    pub(crate) notes: Vec<usize>,
    /// When it is struck, in seconds: its earliest note.
    pub(crate) start: f64,
    /// Its place in its bar, when the bar's beats are known.
    pub(crate) slot: Option<Slot>,
    /// Its visit and staff.
    pub(crate) visit: u32,
    pub(crate) staff: u32,
}

/// The direction a note's flags give, if any.
fn direction(f: u16) -> Option<Direction> {
    if f & flags::DOWNSTROKE != 0 {
        Some(Direction::Down)
    } else if f & flags::UPSTROKE != 0 {
        Some(Direction::Up)
    } else {
        None
    }
}

/// The direction a finger plays: the thumb down, the others up.
fn of_finger(finger: u8) -> Direction {
    if finger == 0 {
        Direction::Down
    } else {
        Direction::Up
    }
}

fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
    }
}

/// Whether the hand strikes the note: picked, and not a grace note.
fn struck(n: &PlayedNote) -> bool {
    n.attack == attack::PICKED && n.flags & flags::GRACE == 0
}

/// The track's struck notes, gathered into strokes in time order.
fn strokes(track: &Perform, slots: &HashMap<(u32, u32, u32, u32), Slot>) -> Vec<Stroke> {
    let bar = |visit: u32| {
        track
            .visits
            .get(visit as usize)
            .copied()
            .unwrap_or(u32::MAX)
    };
    let mut by_place: HashMap<(u32, u32, i64), usize> = HashMap::new();
    let mut out: Vec<Stroke> = Vec::new();
    for (i, n) in track.notes.iter().enumerate() {
        if !struck(n) {
            continue;
        }
        let slot = slots
            .get(&(n.staff, bar(n.visit), n.voice, n.beat))
            .copied();
        // Notes of a strum start a little apart: a stroke is its place in
        // the bar, or its beat when the bar's beats aren't known.
        let place = match slot {
            Some(s) => (s.at * 1e6).round() as i64,
            None => -1 - i64::from(n.beat) - 1_000_000 * i64::from(n.voice),
        };
        let key = (n.visit, n.staff, place);
        match by_place.get(&key) {
            Some(&k) => {
                let s = &mut out[k];
                s.notes.push(i);
                s.start = s.start.min(n.start);
            }
            None => {
                by_place.insert(key, out.len());
                out.push(Stroke {
                    notes: vec![i],
                    start: n.start,
                    slot,
                    visit: n.visit,
                    staff: n.staff,
                });
            }
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// The pendulum's grid in a quarter note whose strokes are `slots`, from
/// its start `from`: the shortest note's value, `swing` at the coarsest,
/// or the shortest itself when the notes don't fall on that. `None` when
/// they fall on neither.
fn grid(slots: &[Slot], from: f64, swing: f64) -> Option<f64> {
    let shortest = slots.iter().map(|s| s.len).fold(f64::INFINITY, f64::min);
    if !shortest.is_finite() || shortest <= 0.0 {
        return None;
    }
    let on = |g: f64| {
        slots.iter().all(|s| {
            let steps = (s.at - from) / g;
            (steps - steps.round()).abs() < 1e-6
        })
    };
    [shortest.min(swing), shortest].into_iter().find(|g| on(*g))
}

/// The quarter note a place in a bar is in.
fn quarter(at: f64) -> i64 {
    (at / PULSE + 1e-9).floor() as i64
}

/// The pendulum through one quarter note: where it starts, its grid, the
/// direction it starts with.
#[derive(Clone, Copy, Debug)]
struct Swing {
    key: (u32, u32, i64),
    from: f64,
    grid: Option<f64>,
    first: Direction,
}

impl Swing {
    /// Whether its grid has an odd number of steps in a quarter note (a
    /// triplet's three).
    fn odd(&self) -> bool {
        self.grid
            .is_some_and(|g| ((PULSE / g).round() as i64) % 2 == 1)
    }
}

/// The plectrum's direction for each stroke: as written, or as the
/// pendulum swings.
pub(crate) fn pendulum(
    strokes: &[Stroke],
    written: &[Option<Direction>],
    coarsest: f64,
) -> Vec<Direction> {
    let mut out: Vec<Direction> = Vec::with_capacity(strokes.len());
    let mut swing: Option<Swing> = None;
    for (k, s) in strokes.iter().enumerate() {
        let before = out.last().copied();
        let alternate = || before.map_or(Direction::Down, opposite);
        let d = match (written[k], s.slot) {
            (Some(d), _) => d,
            (None, None) => alternate(),
            (None, Some(slot)) => {
                let key = (s.visit, s.staff, quarter(slot.at));
                let now = match swing {
                    Some(w) if w.key == key => w,
                    _ => {
                        // This quarter note's strokes in this bar.
                        let mine: Vec<Slot> = strokes[k..]
                            .iter()
                            .take_while(|o| {
                                (o.visit, o.staff) == (s.visit, s.staff)
                                    && o.slot.is_some_and(|x| quarter(x.at) == key.2)
                            })
                            .filter_map(|o| o.slot)
                            .collect();
                        let from = key.2 as f64 * PULSE;
                        let mut next = Swing {
                            key,
                            from,
                            grid: grid(&mine, from, coarsest),
                            first: Direction::Down,
                        };
                        // Down on the beat, but through triplets the hand
                        // keeps alternating from the beat just before.
                        let through = |w: &Swing| {
                            w.odd() && next.odd() && (w.key.0, w.key.1, w.key.2 + 1) == key
                        };
                        if let Some(last) = swing.filter(through) {
                            next.first = opposite(last.first);
                        }
                        next
                    }
                };
                swing = Some(now);
                match now.grid {
                    Some(g) if ((slot.at - now.from) / g).round() as i64 % 2 == 0 => now.first,
                    Some(_) => opposite(now.first),
                    None => alternate(),
                }
            }
        };
        out.push(d);
    }
    out
}

/// Fingers for a fingerstyle stroke's notes that have none, given the
/// stroke before's lone treble finger, if it had one and still rings into
/// this one. Returns this stroke's lone treble finger.
fn fingers(
    notes: &mut [PlayedNote],
    stroke: &[usize],
    strings: usize,
    lone_before: Option<u8>,
) -> Option<u8> {
    let mut free: Vec<usize> = stroke
        .iter()
        .copied()
        .filter(|&i| flags::finger(notes[i].flags).is_none())
        .collect();
    // The lowest string first (strings count from 1, the highest).
    free.sort_by_key(|&i| std::cmp::Reverse(notes[i].string));
    let thumb = |string: u8| strings >= 5 && usize::from(string) > strings / 2;
    let (bass, mut treble): (Vec<usize>, Vec<usize>) =
        free.into_iter().partition(|&i| thumb(notes[i].string));
    let set = |i: usize, f: u8, notes: &mut [PlayedNote]| {
        notes[i].flags = flags::with_finger(notes[i].flags, Some(f));
    };
    for &i in &bass {
        set(i, 0, notes);
    }
    // More than three treble notes: the lowest go to the thumb.
    while treble.len() > 3 {
        let i = treble.remove(0);
        set(i, 0, notes);
    }
    match treble.as_slice() {
        [] => None,
        [one] => {
            let f = if lone_before == Some(1) { 2 } else { 1 };
            set(*one, f, notes);
            Some(f)
        }
        more => {
            for (k, &i) in more.iter().enumerate() {
                set(i, 1 + k as u8, notes);
            }
            None
        }
    }
}

/// Writes each note's own stroke (this plugin's data on it) into its
/// flags, over its beat's. The beats are every beat of the track
/// (`performs_every_beat`), with their notes.
fn own_strokes(track: &Perform, notes: &mut [PlayedNote]) {
    let beats: HashMap<(u32, u32, u32, u32), &oxiguitar_plugin::score::Beat> = track
        .beats
        .iter()
        .filter(|b| {
            b.content
                .notes
                .iter()
                .any(|n| n.plugins.contains_key(crate::ID))
        })
        .map(|b| ((b.staff, b.bar, b.voice, b.beat), &*b.content))
        .collect();
    if beats.is_empty() {
        return;
    }
    for n in notes {
        let Some(&bar) = track.visits.get(n.visit as usize) else {
            continue;
        };
        let Some(d) = beats
            .get(&(n.staff, bar, n.voice, n.beat))
            .and_then(|b| crate::recommend::played_stroke(b, n))
        else {
            continue;
        };
        n.flags = (n.flags & !(flags::DOWNSTROKE | flags::UPSTROKE))
            | match d {
                Direction::Down => flags::DOWNSTROKE,
                Direction::Up => flags::UPSTROKE,
            };
    }
}

/// The track's notes as the picking hand plays them.
pub fn perform(track: &Perform, calibration: &Calibration) -> Vec<PlayedNote> {
    let touching = calibration.ringing();
    let mut notes = track.notes.clone();
    if !matches!(
        track.class,
        InstrumentClass::Fretted | InstrumentClass::Fretless
    ) {
        return notes;
    }
    own_strokes(track, &mut notes);
    let picking = settings::of_track(&track.settings, track.program);
    let slots = slots(track);
    let strokes = strokes(track, &slots);
    let strings = |staff: u32| {
        track
            .staves
            .get(staff as usize)
            .map_or(0, |s| s.tuning.len())
    };

    // Fingers first (fingerstyle), as they decide the direction.
    if picking == Picking::Fingerstyle {
        let mut lone: Option<(u8, f64)> = None;
        for s in &strokes {
            let rings = |until: f64| until >= s.start - touching;
            let before = lone.filter(|(_, until)| rings(*until)).map(|(f, _)| f);
            let f = fingers(&mut notes, &s.notes, strings(s.staff), before);
            let until = s
                .notes
                .iter()
                .map(|&i| notes[i].end)
                .fold(f64::MIN, f64::max);
            lone = f.map(|f| (f, until));
        }
    }

    // Directions: a note's own (written), its finger's, or the stroke's.
    let written: Vec<Option<Direction>> = strokes
        .iter()
        .map(|s| s.notes.iter().find_map(|&i| direction(notes[i].flags)))
        .collect();
    let swung = match picking {
        Picking::Plectrum => pendulum(&strokes, &written, calibration.swing()),
        Picking::Fingerstyle => written
            .iter()
            .map(|d| d.unwrap_or(Direction::Down))
            .collect(),
    };
    for (s, stroke_direction) in strokes.iter().zip(&swung) {
        for &i in &s.notes {
            let f = notes[i].flags;
            let d = direction(f)
                .or_else(|| flags::finger(f).map(of_finger))
                .unwrap_or(*stroke_direction);
            notes[i].flags = (f & !(flags::DOWNSTROKE | flags::UPSTROKE))
                | match d {
                    Direction::Down => flags::DOWNSTROKE,
                    Direction::Up => flags::UPSTROKE,
                };
        }
    }

    // Restrikes and glides, against the stroke just before.
    for k in 1..strokes.len() {
        let (before, now) = (&strokes[k - 1], &strokes[k]);
        for &i in &now.notes {
            let d = direction(notes[i].flags);
            let same: Vec<&PlayedNote> = before
                .notes
                .iter()
                .map(|&j| &notes[j])
                .filter(|o| direction(o.flags) == d && o.end >= now.start - touching)
                .collect();
            let n = &notes[i];
            let bit = if same
                .iter()
                .any(|o| o.string == n.string && o.staff == n.staff)
            {
                flags::RESTRIKE
            } else if !same.is_empty() {
                flags::GLIDE
            } else {
                0
            };
            notes[i].flags = (notes[i].flags & !(flags::RESTRIKE | flags::GLIDE)) | bit;
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use oxiguitar_plugin::PlayedBeat;
    use oxiguitar_plugin::api::message::PerformStaff;
    use oxiguitar_plugin::score::{Beat, Tuplet};

    use super::*;

    /// A beat of `value`, `dots` dots, in `tuplet` (notes, in the time of).
    fn duration(value: NoteValue, dots: u8, tuplet: Option<(u8, u8)>) -> Duration {
        Duration {
            value,
            dots,
            tuplets: tuplet
                .map(|(notes, in_time_of)| Tuplet { notes, in_time_of })
                .into_iter()
                .collect(),
        }
    }

    /// One bar at 60 bpm (a quarter is a second) of beats of these
    /// durations, each a note on its string (0 for a rest), as the host
    /// gives them to a performer.
    fn track(beats: &[(Duration, u8)], settings: &str, program: u8) -> Perform {
        let mut at = 0.0;
        let mut played = Vec::new();
        let mut notes = Vec::new();
        for (k, (d, string)) in beats.iter().enumerate() {
            let seconds = length(d) * 4.0;
            played.push(PlayedBeat {
                start: at,
                end: at + seconds,
                staff: 0,
                bar: 0,
                voice: 0,
                beat: k as u32,
                content: Box::new(Beat {
                    duration: d.clone(),
                    ..Beat::default()
                }),
            });
            if *string > 0 {
                notes.push(PlayedNote {
                    staff: 0,
                    voice: 0,
                    visit: 0,
                    beat: k as u32,
                    string: *string,
                    key: 40 + 5 * (6 - string.min(&6)),
                    start: at,
                    end: at + seconds,
                    velocity: 95,
                    sound: 0,
                    harmonic: 0,
                    attack: attack::PICKED,
                    flags: 0,
                    pitch: Vec::new(),
                });
            }
            at += seconds;
        }
        Perform {
            track: 0,
            class: InstrumentClass::Fretted,
            visits: vec![0],
            notes,
            beats: played,
            program,
            staves: vec![PerformStaff {
                tuning: vec![64, 59, 55, 50, 45, 40],
                capo: 0,
            }],
            settings: settings.into(),
        }
    }

    /// `perform` with the default calibration.
    fn play(track: &Perform) -> Vec<PlayedNote> {
        perform(track, &Calibration::default())
    }

    const PLECTRUM: &str = r#"{"picking": "plectrum"}"#;
    const FINGERS: &str = r#"{"picking": "fingerstyle"}"#;

    /// Each note's direction, as D or U, and restrike (!) or glide (~).
    fn strokes_of(notes: &[PlayedNote]) -> String {
        notes
            .iter()
            .map(|n| {
                let d = match direction(n.flags) {
                    Some(Direction::Down) => "D",
                    Some(Direction::Up) => "U",
                    None => "?",
                };
                let how = if n.flags & flags::RESTRIKE != 0 {
                    "!"
                } else if n.flags & flags::GLIDE != 0 {
                    "~"
                } else {
                    ""
                };
                format!("{d}{how}")
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn q() -> Duration {
        duration(NoteValue::Quarter, 0, None)
    }
    fn e() -> Duration {
        duration(NoteValue::Eighth, 0, None)
    }
    fn s() -> Duration {
        duration(NoteValue::Sixteenth, 0, None)
    }

    #[test]
    fn lengths_count_dots_and_tuplets() {
        assert_eq!(length(&q()), 0.25);
        assert_eq!(length(&duration(NoteValue::Quarter, 1, None)), 0.375);
        assert_eq!(length(&duration(NoteValue::Half, 2, None)), 0.875);
        assert!((length(&duration(NoteValue::Eighth, 0, Some((3, 2)))) - 1.0 / 12.0).abs() < 1e-12);
    }

    #[test]
    fn a_plectrum_swings_down_on_the_beat() {
        // Eighths alternate; on one string each stroke changes direction,
        // so nothing restrikes.
        let eighths = track(&[(e(), 3), (e(), 3), (e(), 3), (e(), 3)], PLECTRUM, 29);
        assert_eq!(strokes_of(&play(&eighths)), "D U D U");
        // Quarter notes are all down: each lands on its string still
        // ringing.
        let quarters = track(&[(q(), 3), (q(), 3), (q(), 2)], PLECTRUM, 29);
        assert_eq!(strokes_of(&play(&quarters)), "D D! D~");
        // A gallop: an eighth and two sixteenths.
        let gallop = track(
            &[(e(), 6), (s(), 6), (s(), 6), (e(), 6), (s(), 6), (s(), 6)],
            PLECTRUM,
            29,
        );
        assert_eq!(strokes_of(&play(&gallop)), "D D! U D D! U");
        // A dotted eighth and a sixteenth, then a rest and an offbeat.
        let dotted = duration(NoteValue::Eighth, 1, None);
        let swing = track(&[(dotted, 2), (s(), 2), (e(), 0), (e(), 2)], PLECTRUM, 29);
        assert_eq!(strokes_of(&play(&swing)), "D U U");
    }

    #[test]
    fn the_calibration_sets_the_coarsest_swing_and_how_long_a_note_rings() {
        let quarters = track(&[(q(), 3), (q(), 3), (q(), 3)], PLECTRUM, 29);
        let hand = |swing: f64, ringing_ms: f64| {
            let c = Calibration::default().with(0, swing).unwrap();
            c.with(1, ringing_ms).unwrap()
        };
        // Swinging at most a quarter, quarter notes alternate.
        assert_eq!(strokes_of(&perform(&quarters, &hand(0.0, 5.0))), "D U D");
        // A note cut 10 ms short rings into the next only with a wider
        // window.
        let mut cut = track(&[(q(), 3), (q(), 3)], PLECTRUM, 29);
        cut.notes[0].end -= 0.01;
        assert_eq!(strokes_of(&perform(&cut, &hand(1.0, 5.0))), "D D");
        assert_eq!(strokes_of(&perform(&cut, &hand(1.0, 20.0))), "D D!");
    }

    #[test]
    fn through_triplets_the_hand_keeps_alternating() {
        let t = duration(NoteValue::Eighth, 0, Some((3, 2)));
        let triplets = track(
            &[
                (t.clone(), 3),
                (t.clone(), 3),
                (t.clone(), 3),
                (t.clone(), 3),
                (t.clone(), 3),
                (t, 3),
            ],
            PLECTRUM,
            29,
        );
        assert_eq!(strokes_of(&play(&triplets)), "D U D U D U");
    }

    #[test]
    fn what_the_score_writes_wins() {
        let mut t = track(&[(e(), 3), (e(), 3), (e(), 3)], PLECTRUM, 29);
        t.notes[0].flags = flags::UPSTROKE;
        t.notes[1].flags = flags::UPSTROKE;
        assert_eq!(strokes_of(&play(&t)), "U U! D");
    }

    #[test]
    fn a_note_s_own_stroke_wins_over_its_beat_s_and_the_pendulum() {
        use oxiguitar_plugin::score::{Dynamic, Note, NotePlace};
        let mut t = track(&[(e(), 3), (e(), 3), (e(), 2)], PLECTRUM, 29);
        // The beat says down; the note's own stroke says up.
        t.notes[0].flags = flags::DOWNSTROKE;
        let own = |string, stroke: &str| Note {
            place: NotePlace::Fretted { string, fret: 5 },
            tie: false,
            dynamic: Dynamic::MF,
            effects: Default::default(),
            spelling: None,
            plugins: [(crate::ID.to_owned(), format!(r#"{{"stroke": "{stroke}"}}"#))].into(),
        };
        t.beats[0].content.notes = vec![own(3, "up")];
        t.beats[1].content.notes = vec![own(3, "up")];
        // Data on another string is another note's.
        t.beats[2].content.notes = vec![own(1, "up")];
        assert_eq!(strokes_of(&play(&t)), "U U! D");
    }

    #[test]
    fn fingerstyle_plays_the_thumb_down_and_the_fingers_up() {
        // A bass note, then treble notes on one string: p, then i and m in
        // turn, all up, so each lands on the ringing string.
        let t = track(&[(e(), 6), (e(), 1), (e(), 1), (e(), 1)], FINGERS, 29);
        let played = play(&t);
        assert_eq!(strokes_of(&played), "D U U! U!");
        let fingers: Vec<Option<u8>> = played.iter().map(|n| flags::finger(n.flags)).collect();
        assert_eq!(fingers, [Some(0), Some(1), Some(2), Some(1)]);
        // A written finger wins.
        let mut t = track(&[(e(), 2)], FINGERS, 29);
        t.notes[0].flags = flags::with_finger(0, Some(0));
        assert_eq!(strokes_of(&play(&t)), "D");
    }

    #[test]
    fn a_chord_is_one_stroke_and_fingers_share_it_out() {
        let mut t = track(&[(q(), 6)], FINGERS, 24);
        for string in [3, 2, 1] {
            let mut n = t.notes[0].clone();
            n.string = string;
            n.start += 0.001 * f64::from(string);
            t.notes.push(n);
        }
        let played = play(&t);
        let by_string: Vec<(u8, Option<u8>)> = played
            .iter()
            .map(|n| (n.string, flags::finger(n.flags)))
            .collect();
        assert_eq!(
            by_string,
            [(6, Some(0)), (3, Some(1)), (2, Some(2)), (1, Some(3))]
        );
        // With a plectrum, the whole chord goes down.
        t.settings = PLECTRUM.into();
        assert_eq!(strokes_of(&play(&t)), "D D D D");
    }

    #[test]
    fn nylon_guitars_default_to_fingers_and_other_classes_are_left_alone() {
        let t = track(&[(e(), 1)], "{}", 24);
        assert_eq!(flags::finger(play(&t)[0].flags), Some(1));
        let t = track(&[(e(), 1)], "{}", 29);
        assert_eq!(flags::finger(play(&t)[0].flags), None);
        let mut t = track(&[(e(), 1)], PLECTRUM, 0);
        t.class = InstrumentClass::Keyboard;
        assert_eq!(play(&t), t.notes);
    }

    #[test]
    fn notes_not_picked_and_rests_break_nothing() {
        let mut t = track(&[(e(), 3), (e(), 3), (e(), 0), (e(), 3)], PLECTRUM, 29);
        t.notes[1].attack = attack::LEGATO;
        let played = play(&t);
        // The hammer-on takes no stroke; the offbeat after the rest is up,
        // with nothing ringing into it.
        assert_eq!(direction(played[1].flags), None);
        assert_eq!(strokes_of(&[played[0].clone(), played[2].clone()]), "D U");
    }
}
