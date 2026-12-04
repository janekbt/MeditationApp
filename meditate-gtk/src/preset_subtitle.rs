//! A preset row's subtitle, shared by Setup's starred list and the
//! preset chooser. Core picks the parts; this translates them.

use std::collections::HashMap;

use meditate_core::db::Preset;
use meditate_core::format::PresetSubtitlePart;

use crate::i18n::{gettext, ngettext};

/// "<timing> · <label name> · <bells>"; `label_names` maps label uuid
/// to name. Empty when the preset can't be read.
pub fn preset_subtitle(p: &Preset, label_names: &HashMap<String, String>) -> String {
    let parts = meditate_core::format::preset_subtitle(&p.config_json, label_names).unwrap_or_default();
    let texts: Vec<String> = parts
        .into_iter()
        .map(|part| match part {
            PresetSubtitlePart::Stopwatch => gettext("Stopwatch"),
            PresetSubtitlePart::Minutes(m) => ngettext("1 min", "{n} min", m).replace("{n}", &m.to_string()),
            PresetSubtitlePart::Breath(text) | PresetSubtitlePart::Label(text) => text,
            PresetSubtitlePart::Bells(n) => ngettext("1 bell", "{n} bells", n as u32).replace("{n}", &n.to_string()),
        })
        .collect();
    texts.join(" · ")
}
