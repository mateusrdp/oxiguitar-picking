// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! OxiGuitar's picking plugin (mateusrdp/oxiguitar#364, docs/design.md):
//! notes sound as the picking hand plays them, down or up, with a
//! plectrum or the fingers.
//!
//! - `marks` is the palette's tools: Downward and Upward Pickstroke, and
//!   p, i, m and a.
//! - `settings` is a track's choice, Plectrum or Fingerstyle, and
//!   `section` shows it in the Track tab as "Picking"
//!   (`ui/picking.slint`).
//! - `perform` decides how each note is struck, and tells the instrument
//!   through the notes' flags; the MIDI plugin plays it.
//! - `recommend` is Tools > Recommend Picking Directions…: a stroke for
//!   every note by a strategy (alternate, inside or outside sweep
//!   picking, fingerstyle), kept per note (`RecommendWindow`).
//! - `calibration` is the numbers it is most sensitive to, the hand's and
//!   the sound's, tuned in `window` (Plugins > Picking…) and kept in
//!   settings.json; the sound's reach the instrument through the
//!   `picking-sound` service.

use std::sync::Arc;

use oxiguitar_plugin::{
    Error, Host, Perform, Performer, PlayedNote, Plugin, Service, Tool, TrackView, Ui, Value,
};

pub mod automation;
pub mod calibration;
pub mod marks;
pub mod perform;
pub mod recommend;
pub mod section;
pub mod settings;
pub mod window;

/// The plugin's id, under which it keeps its data on notes.
pub const ID: &str = "oxiguitar.picking";

/// The Track tab's section's id in the manifest: a view and a track
/// section.
pub const SECTION: &str = "picking";

/// The service interface the sound's numbers go through, and its method.
pub const SOUND_SERVICE: (&str, &str) = ("picking-sound", "calibration");

/// The plugin.
#[derive(Debug)]
pub struct PickingPlugin {
    section: section::Section,
    tools: Vec<(&'static str, marks::MarkTool)>,
    settings: window::SettingsTool,
    track: automation::TrackTool,
    recommend: recommend::RecommendTool,
}

impl Plugin for PickingPlugin {
    fn start(host: Host) -> Result<PickingPlugin, Error> {
        let calibrations = Arc::new(window::Calibrations::new(&host));
        Ok(PickingPlugin {
            tools: marks::Mark::ALL
                .iter()
                .map(|(id, mark)| (*id, marks::MarkTool::new(host.clone(), *mark)))
                .collect(),
            recommend: recommend::RecommendTool {
                host: host.clone(),
                calibrations: calibrations.clone(),
                open: std::sync::Mutex::new(None),
            },
            settings: window::SettingsTool {
                calibrations,
                host: host.clone(),
            },
            track: automation::TrackTool { host: host.clone() },
            section: section::Section::new(host),
        })
    }

    fn tool(&self, id: &str) -> Option<&dyn Tool> {
        if id == window::WINDOW {
            return Some(&self.settings);
        }
        if id == "track" {
            return Some(&self.track);
        }
        if id == recommend::WINDOW {
            return Some(&self.recommend);
        }
        self.tools
            .iter()
            .find(|(t, _)| *t == id)
            .map(|(_, tool)| tool as &dyn Tool)
    }

    fn service(&self, interface: &str, id: &str) -> Option<&dyn Service> {
        (interface == SOUND_SERVICE.0 && id == SOUND_SERVICE.1).then_some(self as &dyn Service)
    }

    fn performer(&self) -> Option<&dyn Performer> {
        Some(self)
    }

    fn ui(&self) -> Option<&dyn Ui> {
        Some(self)
    }
}

/// The Track tab's section and the settings window.
impl Ui for PickingPlugin {
    fn shown(&self, view: &str, track: Option<&TrackView>) -> Result<(), Error> {
        self.section.shown(view, track)
    }

    fn callback(&self, view: &str, callback: &str, args: Vec<Value>) -> Result<(), Error> {
        match (view, callback) {
            (SECTION, _) => self.section.callback(view, callback, args),
            (window::WINDOW, "ok" | "cancel") => {
                self.settings.finish(callback == "ok", true)?;
                self.settings.host.close_view(view)
            }
            (window::WINDOW, "apply") => self.settings.finish(true, false),
            (window::WINDOW, _) => self.settings.on(callback, &args),
            (recommend::WINDOW, "ok" | "cancel") => {
                // The window closes first: the report goes to the footer.
                self.recommend.host.close_view(view)?;
                if let Some(report) = self.recommend.finish(callback == "ok")? {
                    self.recommend
                        .host
                        .notify(oxiguitar_plugin::Level::Info, report);
                }
                Ok(())
            }
            (recommend::WINDOW, _) => self.recommend.on(callback, &args),
            _ => Ok(()),
        }
    }

    fn closed(&self, view: &str, _accepted: bool) -> Result<(), Error> {
        match view {
            window::WINDOW => self.settings.finish(false, true),
            recommend::WINDOW => self.recommend.finish(false).map(|_| ()),
            _ => Ok(()),
        }
    }
}

impl Performer for PickingPlugin {
    fn perform(&self, track: &Perform) -> Result<Vec<PlayedNote>, Error> {
        Ok(perform::perform(track, &self.settings.calibrations.kept()))
    }
}

/// `picking-sound`: the sound's numbers, a JSON object of
/// [`calibration::SOUND`]'s keys, for the instrument getting ready to play.
impl Service for PickingPlugin {
    fn call(&self, method: &str, _input: &[u8]) -> Result<Vec<u8>, Error> {
        match method {
            "constants" => Ok(self.settings.calibrations.kept().sound_json()),
            _ => Err(Error::new(
                oxiguitar_plugin::ErrorKind::NotFound,
                format!("{} has no method {method}", SOUND_SERVICE.0),
            )),
        }
    }
}

oxiguitar_plugin::export_plugin!(PickingPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = include_str!("../manifest.json");

    #[test]
    fn the_manifest_is_valid_for_the_plugin() {
        let problems =
            oxiguitar_plugin::check::<PickingPlugin>(MANIFEST, env!("CARGO_PKG_VERSION"));
        assert!(problems.is_empty(), "{}", problems.join("; "));
    }

    #[test]
    fn every_palette_tool_is_in_the_manifest() {
        let manifest: oxiguitar_plugin::serde_json::Value =
            oxiguitar_plugin::serde_json::from_str(MANIFEST).unwrap();
        let ids: Vec<&str> = manifest["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t.get("palette").is_some())
            .filter_map(|t| t["id"].as_str())
            .collect();
        let ours: Vec<&str> = marks::Mark::ALL.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ours);
    }

    /// The file compiles as OxiGuitar compiles it, with every property and
    /// callback the Recommend Picking Directions window uses.
    #[test]
    fn the_slint_file_has_what_the_recommend_window_sets_and_hears() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/picking.slint");
        let compiled = oxiguitar_plugin_test::compile_ui_file(&file).unwrap();
        let window = compiled
            .components
            .into_iter()
            .find(|c| c.name == "RecommendWindow")
            .unwrap();
        let choice = recommend::Choice {
            strategy: recommend::Strategy::Alternate,
            selected: false,
        };
        for (name, _) in recommend::properties(choice) {
            assert!(window.properties.contains(&name), "{name}");
        }
        for name in ["strategy-chosen", "selected-toggled", "ok", "cancel"] {
            assert!(window.callbacks.iter().any(|c| c == name), "{name}");
        }
    }
}
