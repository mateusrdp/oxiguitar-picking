# Changelog

All notable changes to the picking plugin. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-30

### Added

- **The picking plugin** (mateusrdp/oxiguitar#364): notes sound as the picking hand plays them. The Track tab's **Picking** section chooses **Plectrum** or **Fingerstyle** for a fretted or fretless track (a track nobody set follows its instrument: fingers for the nylon guitar and the fingered bass). With a plectrum the hand swings down on the beat and up off it; fingerstyle, the thumb plays the bass strings down and i, m and a the treble strings up. A stroke in the same direction as the one before restrikes its ringing string (percussive) or glides on to another (smoother). What the score writes always wins.
- **The palette's Downward and Upward Pickstroke and p, i, m, a buttons**, which were OxiGuitar's own (Right-Hand Fingering stepped through the fingers): on the caret's beat or note, or the selection; pressed again, the mark comes off.
- **Plugins → Picking…**: a slider for each number the picking is most sensitive to (the hand's coarsest swing and how long a note counts as ringing; how much softer an upstroke is, the onsets, where the tone starts, the pick's brightness, the restrike's tick and the glide), kept in `settings.json` with Apply or OK. The sound's numbers reach the MIDI plugin through the plugin's `picking-sound` service.
- Needs OxiGuitar 0.26 or later (plugin interface 3.1), and a sound plugin that plays how notes are struck, such as the MIDI plugin.
