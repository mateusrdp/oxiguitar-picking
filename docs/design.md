# The picking plugin: design

mateusrdp/oxiguitar#364. How the picking hand strikes the strings, decided per note and heard through the instrument.

## Decided by Mateus (30 Nov 2026)

- A plugin of its own (oxiguitar-picking), only for picked instruments (fretted and fretless tracks, not bowed).
- The Track tab's section **Picking**: Fingerstyle or Plectrum. A track nobody set follows its instrument: Fingerstyle for General MIDI 24 (nylon guitar) and 33 (fingered bass), Plectrum otherwise.
- The palette's Upward and Downward Pickstroke and the fingers p, i, m, a are this plugin's buttons, one per finger, moved out of the core (the core keeps holding, reading, writing and drawing the marks, its Note tab and Shift + D, Shift + U).
- Fingerstyle: p is a downstroke, i, m, a upstrokes. The same direction on the same ringing string is percussive, onto another string smoother, for fingers by their direction as for a plectrum.
- The sound is the instrument's (the MIDI plugin's `src/pluck.rs`): interface 3.1 carries each note's stroke in its flags; oxiguitar-eq and oxiguitar-nam need nothing.

## The interface it needs (3.1)

- `realtime::flags::{DOWNSTROKE, UPSTROKE, FINGER, RESTRIKE, GLIDE}` and `flags::finger`, `flags::with_finger`. The timeline sets the written ones; this plugin the rest.
- The manifest's `performs_every_beat`: `Perform::beats` holds every beat of the track, so the plugin knows where each note falls in its bar (`perform::slots`).

## The calibration (Mateus, 30 Nov 2026)

"A settings page for this plugin (to live in Plugins / Picking...) with the constants to which it's most sensitive", saved in settings.json; the sound's constants tuned there too (his choice over a page in the MIDI plugin).

- `src/calibration.rs`: the knobs (key, name, default, range, step, unit): the hand's `swing` (0 quarter, 1 eighth, 2 sixteenth) and `ringing_ms`; the sound's `upstroke_db`, `upstroke_onset_ms`, `finger_onset_ms`, `thumb_onset_ms`, `tone_hz`, `plectrum_lift_db`, `restrike_pick_db`, `restrike_finger_db`, `tick_ms`, `tick_harmonic`, `glide_db`, `glide_onset_ms`. Kept in the plugin's settings (settings.json, `oxiguitar.picking.calibration`); missing, unreadable or out of range is the default.
- `src/window.rs`, `PickingWindow`: the tool Picking… (Plugins menu, `edits: false`) opens it; Apply and OK save, Cancel forgets what wasn't applied, Defaults. Saving makes OxiGuitar play the song again and prepare its instruments again (the core counts a performer's settings as sound since #364).
- **The `picking-sound` service** (interface `picking-sound`, id `calibration`, method `constants`, no input): a JSON object of the sound's keys and values, in dB, ms, Hz and harmonics. The MIDI plugin lists it under `requires`, asks it in each `Prepare`, takes each key it knows within its own ranges, and keeps its defaults (the same numbers) for the rest, or for all when no picking plugin answers.

## The model

`src/perform.rs`, in four passes over the track's struck notes (picked, not grace notes), gathered into strokes (one visit of a bar, one staff, one place in the bar, every voice):

1. Fingerstyle: fingers for the notes that have none: the thumb for the lower half of the strings (five strings or more), the fingers for the rest, lowest first (one note i, or m after a lone i that still rings; two i m; three i m a; more to the thumb).
2. Directions: a note's written direction, else its finger's (p down, the others up), else the stroke's. A plectrum's stroke follows the pendulum: per quarter note, the grid of the shortest note starting in it (an eighth at most; the shortest itself when the notes aren't on that grid), even steps down; triplet runs (an odd number of steps a quarter) carry the alternation from the quarter just before. Off any grid, a stroke goes against the one before.
3. Restrike and glide, against the stroke just before: a note whose direction a note of that stroke shares, still ringing (ending at most 5 ms before), on the same string restrikes; on another string glides.
4. Everything else of each note is left as it came.

## Recommend Picking Directions (#5, 6 Dec 2026)

Asked by Mateus in the issue: Tools > Recommend Picking Directions… with a Strategy combo box (alternate picking, inside sweep picking, outside sweep picking, fingerstyle) and a "Selected only" tickbox; the track's picking set to Plectrum unless fingerstyle; strokes by the tab's note disposition; "look up online the definitions of those strategies". Decided in session 76: strokes always **per note**, as plugin data on the note, with the beat's stroke written too when every note agrees.

The definitions, from guitar teaching (Guitar World, Premier Guitar, Wikipedia's alternate, sweep and economy picking):

- Alternate picking: strict down-up alternation regardless of string changes; downbeats down, upbeats up; the hand keeps moving through short gaps. `src/recommend.rs` uses `perform::pendulum`, the same as playback.
- Inside picking: at a change of string the pick attacks both strings from the gap between them (an upstroke on the lower string, a downstroke on the higher); outside picking from their outer sides. Sweep and economy picking: at a change of string, pick in the direction of travel. Mateus (8 Dec 2026) defined the two by Dummies' "Inside and Outside Picking on the Guitar": **inside picking** and **outside picking** are strict alternate picking whose changes of string are crossed from between the strings or from around them. As built: strict alternation through each phrase (a phrase ends at a rest; a strum is one stroke), starting with the stroke that makes most changes of string between single notes inside (or outside); where both starts make as many, the pendulum's stroke. A phrase with an odd number of notes on a string can't make every crossing inside: the choice is the best the alternation allows.
- Fingerstyle: the thumb on the lower half of the strings (five strings or more) down, the fingers up, as `perform`.

As built: per voice of each staff, in score order; a strum alternates and leaves the hand on its last string; a rest restarts the sweep strategies from the pendulum; tied notes and notes after a hammer-on, pull-off or legato slide on their string get no stroke. Data `{"stroke": "down" | "up"}` under `oxiguitar.picking` on the note; `perform::own_strokes` puts it in the flags as written. The palette's (and automation's) beat strokes take the notes' own off.

## Not done

- No strum spread is added to unmarked chords: a chord sounds as the timeline gives it (Mateus's rule that the sound is what the cursor shows).
- Economy and strict alternate picking as choices while playing: the pendulum only, with written strokes to override it. Tools > Recommend Picking Directions… writes the other strategies as strokes.
