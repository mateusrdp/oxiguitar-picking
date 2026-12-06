// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The palette's picking tools (mateusrdp/oxiguitar#364): Downward and
//! Upward Pickstroke on beats, and p, i, m and a on notes. They write the
//! score's own marks (a beat's `pick_stroke`, a note's `right_finger`),
//! which every format keeps and the page draws; this plugin owns the
//! buttons and plays the marks (`perform`).
//!
//! Each tool acts as the palette's effects do: on the caret's beat (a pick
//! stroke) or the note on the caret's string (a finger), or on every beat
//! or note selected; on, unless every one already has it, then off. One
//! change, one step to undo.

use oxiguitar_plugin::score::{Beat, BeatKind, NotePlace, Score, StrokeDirection};
use oxiguitar_plugin::{Error, Host, Selection, Tool};

/// What a tool writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// A pick stroke on the beat.
    Stroke(StrokeDirection),
    /// A right-hand finger on the note: p = 0, i = 1, m = 2, a = 3.
    Finger(u8),
}

impl Mark {
    /// Every tool, by its id in the manifest.
    pub const ALL: [(&'static str, Mark); 6] = [
        ("pickstroke-down", Mark::Stroke(StrokeDirection::Down)),
        ("pickstroke-up", Mark::Stroke(StrokeDirection::Up)),
        ("finger-p", Mark::Finger(0)),
        ("finger-i", Mark::Finger(1)),
        ("finger-m", Mark::Finger(2)),
        ("finger-a", Mark::Finger(3)),
    ];

    /// The change's name, for Undo.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Mark::Stroke(StrokeDirection::Down) => "Downward Pickstroke",
            Mark::Stroke(StrokeDirection::Up) => "Upward Pickstroke",
            Mark::Finger(_) => "Right-Hand Fingering",
        }
    }
}

/// A beat's place: track, staff, bar, voice, beat.
pub(crate) type Place = [usize; 5];

/// The beats `selection` covers that hold notes, with the caret's string
/// (0 for none, or for a selection of beats).
fn places(score: &Score, selection: &Selection) -> (Vec<Place>, u8) {
    let i = |n: u32| n as usize;
    let mut out = Vec::new();
    let mut string = 0;
    let voice_beats = |out: &mut Vec<Place>, t: usize, s: usize, bar: usize, v: usize| {
        let count = score
            .tracks
            .get(t)
            .and_then(|tr| tr.staves.get(s))
            .and_then(|st| st.bars.get(bar))
            .and_then(|b| b.voices.get(v))
            .map_or(0, |voice| voice.beats.len());
        (0..count).for_each(|b| out.push([t, s, bar, v, b]));
    };
    match *selection {
        Selection::Caret {
            track,
            staff,
            voice,
            bar,
            beat,
            string: on,
        } => {
            out.push([i(track), i(staff), i(bar), i(voice), i(beat)]);
            string = on;
        }
        Selection::Beats {
            track,
            staff,
            voice,
            from,
            to,
        } => {
            let (t, s, v) = (i(track), i(staff), i(voice));
            for bar in i(from.bar)..=i(to.bar) {
                let mut beats = Vec::new();
                voice_beats(&mut beats, t, s, bar, v);
                out.extend(beats.into_iter().filter(|p| {
                    (bar > i(from.bar) || p[4] >= i(from.beat))
                        && (bar < i(to.bar) || p[4] <= i(to.beat))
                }));
            }
        }
        Selection::Bars {
            first_track,
            last_track,
            first_bar,
            last_bar,
        } => {
            for t in i(first_track)..=i(last_track) {
                let Some(track) = score.tracks.get(t) else {
                    continue;
                };
                for (s, staff) in track.staves.iter().enumerate() {
                    for bar in i(first_bar)..=i(last_bar) {
                        let voices = staff.bars.get(bar).map_or(0, |b| b.voices.len());
                        for v in 0..voices {
                            voice_beats(&mut out, t, s, bar, v);
                        }
                    }
                }
            }
        }
    }
    out.retain(|p| beat_at(score, *p).is_some_and(|b| b.kind == BeatKind::Notes));
    (out, string)
}

pub(crate) fn beat_at(score: &Score, [t, s, bar, v, b]: Place) -> Option<&Beat> {
    score
        .tracks
        .get(t)?
        .staves
        .get(s)?
        .bars
        .get(bar)?
        .voices
        .get(v)?
        .beats
        .get(b)
}

pub(crate) fn beat_at_mut(score: &mut Score, [t, s, bar, v, b]: Place) -> Option<&mut Beat> {
    score
        .tracks
        .get_mut(t)?
        .staves
        .get_mut(s)?
        .bars
        .get_mut(bar)?
        .voices
        .get_mut(v)?
        .beats
        .get_mut(b)
}

/// Whether the note at `string` is one a finger mark at the caret's
/// `caret` string goes on: the note on that string, or every note when
/// there is no caret string.
fn takes(note: NotePlace, caret: u8) -> bool {
    match note {
        NotePlace::Fretted { string, .. } => caret == 0 || string == caret,
        NotePlace::Pitched(_) => caret == 0,
    }
}

/// Writes `mark` on the beats at `places` (or takes it off, when every one
/// already has it); `caret` is the caret's string for a finger. Whether
/// anything changed.
pub fn toggle(score: &mut Score, places: &[Place], caret: u8, mark: Mark) -> bool {
    let has = |b: &Beat| match mark {
        Mark::Stroke(d) => b.effects.pick_stroke == Some(d),
        Mark::Finger(f) => b
            .notes
            .iter()
            .filter(|n| takes(n.place, caret))
            .all(|n| n.effects.right_finger == Some(f)),
    };
    let targets: Vec<Place> = places
        .iter()
        .copied()
        .filter(|p| match mark {
            Mark::Stroke(_) => true,
            Mark::Finger(_) => {
                beat_at(score, *p).is_some_and(|b| b.notes.iter().any(|n| takes(n.place, caret)))
            }
        })
        .collect();
    if targets.is_empty() {
        return false;
    }
    let off = targets.iter().all(|p| beat_at(score, *p).is_some_and(has));
    for p in &targets {
        let Some(beat) = beat_at_mut(score, *p) else {
            continue;
        };
        match mark {
            Mark::Stroke(d) => {
                beat.effects.pick_stroke = (!off).then_some(d);
                // The beat's stroke is set by hand: its notes' own strokes
                // (Recommend Picking Directions…) go.
                beat.notes
                    .iter_mut()
                    .for_each(|n| _ = n.plugins.remove(crate::ID));
            }
            Mark::Finger(f) => beat
                .notes
                .iter_mut()
                .filter(|n| takes(n.place, caret))
                .for_each(|n| n.effects.right_finger = (!off).then_some(f)),
        }
    }
    true
}

/// One palette tool.
#[derive(Debug)]
pub struct MarkTool {
    host: Host,
    mark: Mark,
}

impl MarkTool {
    /// The tool writing `mark`.
    pub fn new(host: Host, mark: Mark) -> MarkTool {
        MarkTool { host, mark }
    }
}

impl Tool for MarkTool {
    /// From the palette, a switch at the caret or the selection; run as
    /// told, set where the options say (`crate::automation::mark`).
    fn run(&self, options: Option<&oxiguitar_plugin::serde_json::Value>) -> Result<String, Error> {
        if let Some(options) = options {
            return crate::automation::mark(&self.host, self.mark, options);
        }
        let Some((revision, mut score)) = self.host.score()? else {
            return Ok("No score is open.".into());
        };
        // Asked for as the tool runs: where the caret is now.
        let Some(selection) = self.host.selection()? else {
            return Ok(String::new());
        };
        let (places, caret) = places(&score, &selection);
        if !toggle(&mut score, &places, caret, self.mark) {
            return Ok(match self.mark {
                Mark::Stroke(_) => "Put the caret on a beat with notes first.".into(),
                Mark::Finger(_) => "Put the caret on a note first.".into(),
            });
        }
        self.host.apply(revision, self.mark.name(), score)?;
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use oxiguitar_plugin::Position;
    use oxiguitar_plugin::score::{Bar, Dynamic, Note, NoteEffects, Staff, Track, Voice};

    use super::*;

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

    /// One track, one bar: a chord on strings 2 and 3, a rest, a note on
    /// string 1.
    fn score() -> Score {
        let beats = vec![
            Beat {
                notes: vec![note(2), note(3)],
                ..Beat::default()
            },
            Beat {
                kind: BeatKind::Rest,
                ..Beat::default()
            },
            Beat {
                notes: vec![note(1)],
                ..Beat::default()
            },
        ];
        Score {
            tracks: vec![Track {
                staves: vec![Staff {
                    bars: vec![Bar {
                        voices: vec![Voice { beats }],
                        ..Bar::default()
                    }],
                    ..Staff::default()
                }],
                ..Track::default()
            }],
            ..Score::default()
        }
    }

    fn all_beats() -> Selection {
        Selection::Beats {
            track: 0,
            staff: 0,
            voice: 0,
            from: Position { bar: 0, beat: 0 },
            to: Position { bar: 0, beat: 2 },
        }
    }

    fn beats(score: &Score) -> &[Beat] {
        &score.tracks[0].staves[0].bars[0].voices[0].beats
    }

    #[test]
    fn a_pick_stroke_goes_on_every_selected_beat_with_notes_then_comes_off() {
        let mut s = score();
        let (at, _) = places(&s, &all_beats());
        assert_eq!(at.len(), 2, "the rest takes none");
        let up = Mark::Stroke(StrokeDirection::Up);
        assert!(toggle(&mut s, &at, 0, up));
        let strokes: Vec<_> = beats(&s).iter().map(|b| b.effects.pick_stroke).collect();
        assert_eq!(
            strokes,
            [Some(StrokeDirection::Up), None, Some(StrokeDirection::Up)]
        );
        assert!(toggle(&mut s, &at, 0, up));
        assert!(beats(&s).iter().all(|b| b.effects.pick_stroke.is_none()));
        // A down stroke replaces an up one.
        assert!(toggle(&mut s, &at, 0, up));
        assert!(toggle(&mut s, &at, 0, Mark::Stroke(StrokeDirection::Down)));
        assert_eq!(
            beats(&s)[0].effects.pick_stroke,
            Some(StrokeDirection::Down)
        );
    }

    #[test]
    fn a_finger_goes_on_the_note_on_the_caret_s_string_or_every_selected_note() {
        let mut s = score();
        let caret = Selection::Caret {
            track: 0,
            staff: 0,
            voice: 0,
            bar: 0,
            beat: 0,
            string: 3,
        };
        let (at, string) = places(&s, &caret);
        assert!(toggle(&mut s, &at, string, Mark::Finger(1)));
        let fingers: Vec<_> = beats(&s)[0]
            .notes
            .iter()
            .map(|n| n.effects.right_finger)
            .collect();
        assert_eq!(fingers, [None, Some(1)]);
        // No note on the caret's string: nothing to do.
        let (at, _) = places(
            &s,
            &Selection::Caret {
                track: 0,
                staff: 0,
                voice: 0,
                bar: 0,
                beat: 0,
                string: 5,
            },
        );
        assert!(!toggle(&mut s, &at, 5, Mark::Finger(1)));
        // A selection: every note, on unless all have it.
        let (at, string) = places(&s, &all_beats());
        assert!(toggle(&mut s, &at, string, Mark::Finger(3)));
        assert!(
            beats(&s)
                .iter()
                .flat_map(|b| &b.notes)
                .all(|n| n.effects.right_finger == Some(3))
        );
        assert!(toggle(&mut s, &at, string, Mark::Finger(3)));
        assert!(
            beats(&s)
                .iter()
                .flat_map(|b| &b.notes)
                .all(|n| n.effects.right_finger.is_none())
        );
    }
}
