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

## The model

`src/perform.rs`, in four passes over the track's struck notes (picked, not grace notes), gathered into strokes (one visit of a bar, one staff, one place in the bar, every voice):

1. Fingerstyle: fingers for the notes that have none: the thumb for the lower half of the strings (five strings or more), the fingers for the rest, lowest first (one note i, or m after a lone i that still rings; two i m; three i m a; more to the thumb).
2. Directions: a note's written direction, else its finger's (p down, the others up), else the stroke's. A plectrum's stroke follows the pendulum: per quarter note, the grid of the shortest note starting in it (an eighth at most; the shortest itself when the notes aren't on that grid), even steps down; triplet runs (an odd number of steps a quarter) carry the alternation from the quarter just before. Off any grid, a stroke goes against the one before.
3. Restrike and glide, against the stroke just before: a note whose direction a note of that stroke shares, still ringing (ending at most 5 ms before), on the same string restrikes; on another string glides.
4. Everything else of each note is left as it came.

## Not done

- No strum spread is added to unmarked chords: a chord sounds as the timeline gives it (Mateus's rule that the sound is what the cursor shows).
- Economy and strict alternate picking as choices: the pendulum only, with written strokes to override it.
