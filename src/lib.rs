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

use oxiguitar_plugin::{Error, Host, Perform, Performer, PlayedNote, Plugin, Tool, Ui};

pub mod marks;
pub mod perform;
pub mod section;
pub mod settings;

/// The Track tab's section's id in the manifest: a view and a track
/// section.
pub const SECTION: &str = "picking";

/// The plugin.
#[derive(Debug)]
pub struct PickingPlugin {
    section: section::Section,
    tools: Vec<(&'static str, marks::MarkTool)>,
}

impl Plugin for PickingPlugin {
    fn start(host: Host) -> Result<PickingPlugin, Error> {
        Ok(PickingPlugin {
            tools: marks::Mark::ALL
                .iter()
                .map(|(id, mark)| (*id, marks::MarkTool::new(host.clone(), *mark)))
                .collect(),
            section: section::Section::new(host),
        })
    }

    fn tool(&self, id: &str) -> Option<&dyn Tool> {
        self.tools
            .iter()
            .find(|(t, _)| *t == id)
            .map(|(_, tool)| tool as &dyn Tool)
    }

    fn performer(&self) -> Option<&dyn Performer> {
        Some(self)
    }

    fn ui(&self) -> Option<&dyn Ui> {
        Some(&self.section)
    }
}

impl Performer for PickingPlugin {
    fn perform(&self, track: &Perform) -> Result<Vec<PlayedNote>, Error> {
        Ok(perform::perform(track))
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
}
