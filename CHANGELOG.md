# Changelog

All notable changes to the picking plugin. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Security

- **serde 1.0.230**: the version we used (serde 1.0.229, with serde_core and serde_derive) was yanked from crates.io.

## [0.4.0] - 2026-12-08

### Changed

- **Inside and outside picking as guitar teachers mean them** (Mateus, 8 Dec 2026): Recommend Picking Directions' "Inside sweep picking" and "Outside sweep picking" are now **Inside picking** and **Outside picking**: strict alternate picking whose changes of string are crossed from between the two strings (down on the higher, up on the lower) or from around them. Each phrase, up to a rest, starts with the stroke that makes most of its changes of string that way. Before, they started each new string with or against the hand's travel, which could pick twice the same way. Automation keeps the keys `inside` and `outside`.

### Security

- **serde_json 1.0.157** (RUSTSEC-2026-0649, RUSTSEC-2026-0650): a JSON value from untrusted input could overflow the stack, and a `RawValue` read from a map skipped validation.

## [0.3.1] - 2026-12-07

### Added

- **The manifest names the manual** (mateusrdp/oxiguitar-ai#29): its new `manual` key gives the address of this plugin's manual, https://mateusrdp.github.io/oxiguitar-picking/, where OxiGuitar's AI assistant reads how to use the plugin. Older versions of OxiGuitar ignore the key. The SDK is at its tag, `v0.29.0` (plugin interface 3.3), whose manifest check knows the key; the plugin still asks for interface 3.2.

## [0.3.0] - 2026-12-06

### Added

- **Tools → Recommend Picking Directions…** (#5): a window with a **Strategy** (alternate picking, inside sweep picking, outside sweep picking, fingerstyle) and **Selected only**. OK gives every struck note of the caret's track, or of the selection, a stroke, as one Undo step. Alternate picking is the pendulum the plugin already plays: down on the beat, up off it, through every change of string. Inside sweep picking alternates on a string and starts each new string the way the hand travels (a sweep or an inside crossing, never jumping a string: economy picking); outside sweep picking starts it from outside the two strings. Fingerstyle plays the bass strings down with the thumb and the rest up with the fingers. Tied notes and notes reached by a hammer-on, pull-off or legato slide get none. The track's picking becomes Fingerstyle or Plectrum to match.
- **Strokes per note**: kept as the plugin's data on each note in the song's `.oxg` file, so one beat can go both ways (a pinch); the beat's own pick stroke is written too when its notes agree, and taken off when they don't, so Guitar Pro and the other formats keep what they can. A note's own stroke plays as written, over its beat's. Downward and Upward Pickstroke on a beat take its notes' own strokes off.
- Automation: Recommend Picking Directions… runs with `{"strategy": "alternate" | "inside" | "outside" | "fingerstyle", "selected": false}`.

## [0.2.0] - 2026-12-02

### Added

- **Automation** (mateusrdp/oxiguitar-ai#26): other plugins (such as the AI assistant) and OxiGuitar's command line run the plugin's tools with options, without a window. The six palette tools set (rather than switch) a stroke or a finger on the beats they name, a finger only on the strings named; a new `track` tool, in no menu, sets a track's picking to Plectrum, Fingerstyle or back to its instrument's; Picking… sets any of its knobs, or all back to their defaults. Places are named as the core's tools name them: a track by number, name or "all", bars, beats and a voice, or the selection. Each change to a song is one step Undo takes back. Needs OxiGuitar with plugin interface 3.2 (the SDK is pinned to mateusrdp/oxiguitar#373's commit until its release).

## [0.1.0] - 2026-11-30

### Added

- **The picking plugin** (mateusrdp/oxiguitar#364): notes sound as the picking hand plays them. The Track tab's **Picking** section chooses **Plectrum** or **Fingerstyle** for a fretted or fretless track (a track nobody set follows its instrument: fingers for the nylon guitar and the fingered bass). With a plectrum the hand swings down on the beat and up off it; fingerstyle, the thumb plays the bass strings down and i, m and a the treble strings up. A stroke in the same direction as the one before restrikes its ringing string (percussive) or glides on to another (smoother). What the score writes always wins.
- **The palette's Downward and Upward Pickstroke and p, i, m, a buttons**, which were OxiGuitar's own (Right-Hand Fingering stepped through the fingers): on the caret's beat or note, or the selection; pressed again, the mark comes off.
- **Plugins → Picking…**: a slider for each number the picking is most sensitive to (the hand's coarsest swing and how long a note counts as ringing; how much softer an upstroke is, the onsets, where the tone starts, the pick's brightness, the restrike's tick and the glide), kept in `settings.json` with Apply or OK. The sound's numbers reach the MIDI plugin through the plugin's `picking-sound` service.
- Needs OxiGuitar 0.26 or later (plugin interface 3.1), and a sound plugin that plays how notes are struck, such as the MIDI plugin.
