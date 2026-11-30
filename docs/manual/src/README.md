# Picking plugin

A string sounds different depending on how it's struck. A downstroke with a pick has more punch than an upstroke. A plectrum is brighter than a fingertip. And when the pick hits the same string twice in the same direction, it has to come back over the string first, and you hear it land: that's the chug in a run of downstrokes. This plugin gives OxiGuitar's playback those differences.

You choose per track, in the Track tab's **Picking** section, whether it's played with a **Plectrum** or **Fingerstyle**. The plugin then works out how each note is struck, and the sound plugin plays it that way. What you write always wins: pick strokes and right-hand fingers on the page are played exactly as marked. The plugin also puts the palette's pick-stroke and finger buttons there for you to write them.

It changes only what you hear. The score, the tablature and the saved file stay exactly as written, apart from the marks you add with its buttons.

## What it plays

- **With a plectrum**, the hand swings like a pendulum: down on the beat, up in between. Eighths and sixteenths alternate down and up, a gallop is played down, down-up, and quarter notes are all downstrokes.
- **Fingerstyle**, the thumb (p) plays the bass strings, striking down, and the index, middle and ring fingers (i, m, a) play the treble strings, striking up. A run of notes on the treble strings alternates i and m.
- **Twice the same way**: when a stroke goes the same way as the one before, on the same string while it still rings, it sounds percussive. When it goes on to another string, it sounds smoother, as a sweep does.

The sound itself comes from the sound plugin: the [MIDI plugin's manual](https://mateusrdp.github.io/oxiguitar-midi/) explains what each kind of stroke sounds like there.
