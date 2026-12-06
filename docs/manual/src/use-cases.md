# How to use it

## Choose how a track is picked

1. Select a guitar or bass track and open the **Track** tab.
2. In the **Picking** section, pick **Plectrum** or **Fingerstyle**.

A track nobody has set plays the way its sound was recorded: Fingerstyle for a nylon-string guitar and a fingered bass, Plectrum for everything else. The choice is saved with the song, beside the score file.

## Write a stroke or a finger

The palette's **Effects** group has six buttons from this plugin:

| Button | What it writes |
| --- | --- |
| Downward Pickstroke | The beat is picked down |
| Upward Pickstroke | The beat is picked up |
| p, i, m, a | The note is played with the thumb, index, middle or ring finger |

Each works on the caret's beat (a stroke) or the note on the caret's string (a finger), or on everything you have selected. Pressed again, the mark comes off. Shift + D and Shift + U also write pick strokes, and the Note tab picks any finger, without this plugin.

What you write is always played as written. The rest the plugin works out.

## Let the plugin suggest the strokes

**Tools → Recommend Picking Directions…** gives every note of the caret's track a stroke, or only the notes you have selected with **Selected only** ticked. Pick a **Strategy**:

- **Alternate picking**: down, up, down, up, whatever string the next note is on. Downstrokes fall on the beat and upstrokes off it, and the hand keeps swinging through short rests, so quarter notes come out all down and eighths alternate. It is what the plugin plays a plectrum track with when nothing is written.
- **Inside sweep picking**: alternate on each string, but the first note on a new string is picked the way the hand is going: down when you move to a higher string, up when you move to a lower one. Where the stroke before already went that way, the pick sweeps on through, two strokes the same way; otherwise the pick crosses between the two strings ("inside"). The pick never has to jump over a string. This is also called economy picking.
- **Outside sweep picking**: alternate on each string, and the first note on a new string is picked from outside the two strings: up when you move to a higher string, down when you move to a lower one.
- **Fingerstyle**: the thumb plays the bass strings down and the fingers play the rest up.

"Higher" and "lower" mean by pitch: the first string is the highest. A chord is one strum that alternates with the stroke before it. Tied notes and notes reached by a hammer-on, pull-off or legato slide get no stroke, since the hand doesn't strike them.

OK writes the strokes as one change, which Undo takes back. Each note keeps its own, so a thumb going down and a finger going up on one beat both show their direction when the song plays. The beat's own pick stroke, the mark on the page that Guitar Pro keeps, is written when all its notes go the same way, and taken off when they don't. The track's picking in the Track tab becomes Fingerstyle for the fingerstyle strategy and Plectrum for the others. Pressing Downward or Upward Pickstroke on a beat afterwards takes its notes' own strokes off: the beat's stroke is the one you set by hand.

## Let another plugin do it

Other plugins, such as the AI assistant, can do all of this for you through the plugin's tools: "pick the whole riff down", "play the classical guitar fingerstyle", "thumb on every note of the sixth string". They change exactly what the palette, the Track tab and Picking… change, and Edit, Undo takes each change to the song back. A stroke or a finger they put stays put when asked again; asked to take one off, they take only that one.

## Tune how it sounds

**Plugins → Picking…** opens a window with a slider for each of the numbers the picking is most sensitive to, so you can tune it by ear:

| Under | Slider | What it sets | Default |
| --- | --- | --- | --- |
| The hand | Coarsest swing | The longest step the picking hand swings in: a quarter (quarter notes alternate), an eighth, or a sixteenth | Eighth |
| | Still ringing within | How long before a stroke a note may end and still count as ringing into it (for restrikes and glides) | 5 ms |
| The sound | Upstroke level, Upstroke onset | How much softer an upstroke is, and how long its start takes to rise | −1.5 dB, 1.5 ms |
| | Finger onset, Thumb onset | How long a finger's and the thumb's start take to rise, on a set recorded with a pick | 2.5 ms, 4 ms |
| | Tone from | Where the fingers' rounder tone and a pick's brighter one start | 2.5 kHz |
| | Plectrum lift | How much brighter a pick is on a set recorded with the fingers | 4 dB |
| | Pick's tick, Finger's tick | How loud a restrike's tick is, against what was ringing | −12 dB, −20 dB |
| | Tick's fall, Tick's pitch | How fast the tick dies away, and how high it is (in harmonics of the note) | 0.8 ms, ×8 |
| | Glide level, Glide onset | How much softer and smoother a glide is | −0.5 dB, 1 ms |

**Apply** keeps them and leaves the window open, so you can press Play and listen; **OK** keeps them and closes it; **Cancel** forgets what you didn't apply; **Defaults** sets every slider back. They're saved in OxiGuitar's `settings.json`, under `oxiguitar.picking`, and the song plays with them from the next Play. The sound's numbers are played by the sound plugin: the MIDI plugin reads them each time it gets a song ready.
