# oxiguitar-picking

Realistic picking for OxiGuitar: notes sound as the picking hand plays them, down or up, with a plectrum or the fingers.

Part of [OxiGuitar](https://github.com/mateusrdp/oxiguitar), a free, open-source
guitar tablature and score viewer, editor and player for Windows, macOS and
Linux. The plugin developer guide lives in the
[OxiGuitar repository](https://github.com/mateusrdp/oxiguitar).

- The Track tab's **Picking** section: **Plectrum** or **Fingerstyle**, per track.
- With a plectrum the hand swings down on the beat and up off it; fingerstyle, the thumb plays down and the fingers up.
- A stroke in the same direction as the one before restrikes its ringing string, or glides on to another.
- The palette's **Downward** and **Upward Pickstroke** and **p**, **i**, **m**, **a** buttons.
- **Tools → Recommend Picking Directions…**: a stroke for every note of the track, or only the selection, by a strategy: **alternate picking**, **inside picking**, **outside picking** or **fingerstyle**. The strokes are kept per note (two directions on one beat are fine, as in a pinch), and the beat's own pick stroke is written too when its notes agree, so Guitar Pro keeps what it can.
- **Plugins → Picking…**: the numbers it is most sensitive to, tuned by ear and kept in `settings.json`.
- **Automation**: other plugins and OxiGuitar's command line run the same tools with options, without a window: strokes and fingers on the beats and strings they name, a track's picking (a `track` tool in no menu), the knobs.

It needs OxiGuitar 1.0 or later and a sound plugin that plays how notes are struck, such as [the MIDI plugin](https://github.com/mateusrdp/oxiguitar-midi). The manual is at <https://mateusrdp.github.io/oxiguitar-picking/>, and `docs/design.md` has the decisions.

## Install

The [manual's install page](https://mateusrdp.github.io/oxiguitar-picking/install.html) says how to install it on each system. On macOS, Homebrew installs it too, from [our tap](https://github.com/mateusrdp/homebrew-oxiguitar): `brew install --cask oxiguitar-picking`.

## Testing

Every test, with one command (`--corpus DIR` adds your own files):

```sh
python3 scripts/test-all.py
```

## Licence

GPL-3.0-or-later. See LICENSE.
Contributions are welcome under the same terms; see
[CONTRIBUTING.md](CONTRIBUTING.md).
