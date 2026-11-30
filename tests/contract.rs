// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The contract suite: builds this crate as an `.oxp` file and checks it
//! through OxiGuitar's own plugin host, as the app would load it, then has
//! the host ask it to play a track with a plectrum and with the fingers.
//! `cargo test` runs it with the rest.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use oxiguitar_host::api::class::InstrumentClass;
use oxiguitar_host::api::message::{Perform, PerformStaff, PlayedBeat, PlayedNote};
use oxiguitar_host::api::realtime::flags;
use oxiguitar_host::api::score::{Beat, Duration, NoteValue};
use oxiguitar_host::{Plugins, SharedSettings, Unheard};

/// This plugin as the `.oxp` file we ship (a debug build), built once.
fn ours() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        // Builds target/oxp/picking.oxp: the package's name, then the
        // file's.
        oxiguitar_plugin_test::build(crate_folder, env!("CARGO_PKG_NAME"), "picking", false)
            .expect("the .oxp file builds")
    })
}

#[test]
fn the_plugin_file_keeps_the_contract() {
    let report = oxiguitar_plugin_test::check(ours());
    for passed in &report.passed {
        println!("ok    {passed}");
    }
    assert!(report.ok(), "failed: {:#?}", report.failed);
}

/// Through the host: four eighths on one string alternate with a plectrum;
/// with the fingers they are i, m, i, m, up, each on its ringing string.
#[test]
fn the_host_plays_a_track_as_it_is_picked() {
    let scratch =
        std::env::temp_dir().join(format!("oxiguitar-picking-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::copy(ours(), scratch.join("picking.oxp")).unwrap();
    let plugins = Plugins::discover(
        std::slice::from_ref(&scratch),
        SharedSettings::default(),
        "x11",
        Arc::new(Unheard),
    );
    assert_eq!(plugins.performers(), ["oxiguitar.picking"]);
    let eighth = Duration {
        value: NoteValue::Eighth,
        ..Duration::default()
    };
    let note = |k: u32| PlayedNote {
        staff: 0,
        voice: 0,
        visit: 0,
        beat: k,
        string: 1,
        key: 64,
        start: f64::from(k) * 0.25,
        end: f64::from(k + 1) * 0.25,
        velocity: 95,
        sound: 0,
        harmonic: 0,
        attack: 0,
        flags: 0,
        pitch: Vec::new(),
    };
    let beat = |k: u32| PlayedBeat {
        start: f64::from(k) * 0.25,
        end: f64::from(k + 1) * 0.25,
        staff: 0,
        bar: 0,
        voice: 0,
        beat: k,
        content: Box::new(Beat {
            duration: eighth.clone(),
            ..Beat::default()
        }),
    };
    let track = |settings: &str| Perform {
        track: 0,
        class: InstrumentClass::Fretted,
        visits: vec![0],
        notes: (0..4).map(note).collect(),
        beats: (0..4).map(beat).collect(),
        program: 25,
        staves: vec![PerformStaff {
            tuning: vec![64, 59, 55, 50, 45, 40],
            capo: 0,
        }],
        settings: settings.into(),
    };
    let played = |settings: &str| -> Vec<u16> {
        plugins
            .try_perform("oxiguitar.picking", track(settings))
            .unwrap()
            .iter()
            .map(|n| n.flags)
            .collect()
    };
    let (d, u) = (flags::DOWNSTROKE, flags::UPSTROKE);
    assert_eq!(played(r#"{"picking": "plectrum"}"#), [d, u, d, u]);
    let fingered = played(r#"{"picking": "fingerstyle"}"#);
    let fingers: Vec<Option<u8>> = fingered.iter().map(|f| flags::finger(*f)).collect();
    assert_eq!(fingers, [Some(1), Some(2), Some(1), Some(2)]);
    assert!(fingered.iter().all(|f| f & u != 0));
    assert!(fingered[1..].iter().all(|f| f & flags::RESTRIKE != 0));
    let _ = std::fs::remove_dir_all(&scratch);
}

/// The calibration lives in settings.json under the plugin's id, and its
/// sound's numbers reach an instrument through the `picking-sound`
/// service.
#[test]
fn the_calibration_in_settings_json_reaches_the_instrument_through_the_service() {
    use oxiguitar_host::Settings;

    let scratch = std::env::temp_dir().join(format!(
        "oxiguitar-picking-calibration-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::copy(ours(), scratch.join("picking.oxp")).unwrap();
    let file = scratch.join("settings.json");
    std::fs::write(
        &file,
        r#"{"oxiguitar.picking": {"calibration": {"upstroke_db": -4, "tick_ms": 2}}}"#,
    )
    .unwrap();
    let shared = SharedSettings::new(Settings::load(&file).unwrap(), Some(file.clone()));
    let plugins = Plugins::discover(
        std::slice::from_ref(&scratch),
        shared,
        "x11",
        Arc::new(Unheard),
    );
    let answer = plugins
        .call_service("picking-sound", "constants", b"")
        .unwrap();
    let sound: oxiguitar_plugin::serde_json::Map<String, oxiguitar_plugin::serde_json::Value> =
        oxiguitar_plugin::serde_json::from_slice(&answer).unwrap();
    assert_eq!(sound["upstroke_db"], -4.0);
    assert_eq!(sound["tick_ms"], 2.0);
    assert_eq!(sound["glide_db"], -0.5, "not set: the default");
    assert!(!sound.contains_key("swing"), "the hand's own stay home");
    let _ = std::fs::remove_dir_all(&scratch);
}
