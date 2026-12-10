//! A preset row's subtitle, shared by Setup's starred list and the
//! preset chooser. Core picks the parts; this translates them.

use std::collections::HashMap;

use meditate_core::db::Preset;
use meditate_core::format::{keep_numbers_with_units, PresetSubtitlePart};

use crate::i18n::{gettext, ngettext};

/// "<timing> · <label name> · <bells>"; `label_names` maps label uuid
/// to name. Empty when the preset can't be read.
pub fn preset_subtitle(p: &Preset, label_names: &HashMap<String, String>) -> String {
    let parts = meditate_core::format::preset_subtitle(&p.config_json, label_names).unwrap_or_default();
    let texts: Vec<String> = parts
        .into_iter()
        .map(|part| match part {
            PresetSubtitlePart::Stopwatch => gettext("Stopwatch"),
            PresetSubtitlePart::Minutes(m) => keep_numbers_with_units(&ngettext("1 min", "{n} min", m).replace("{n}", &m.to_string())),
            PresetSubtitlePart::Breath(text) | PresetSubtitlePart::Label(text) => text,
            PresetSubtitlePart::Bells(n) => keep_numbers_with_units(&ngettext("1 bell", "{n} bells", n as u32).replace("{n}", &n.to_string())),
        })
        .collect();
    texts.join(" · ")
}

#[cfg(test)]
mod tests {
    /// #28: "10 min" never splits across two lines of a preset row.
    #[test]
    fn a_preset_keeps_its_minutes_together() {
        let preset = meditate_core::db::Preset {
            id: 1,
            uuid: meditate_core::db::PresetUuid::new("p"),
            name: "Sitting".into(),
            mode: meditate_core::db::SessionMode::Timer,
            is_starred: true,
            config_json: meditate_core::preset_config::PresetConfig::default().to_json(),
            created_iso: String::new(),
            updated_iso: String::new(),
        };
        assert_eq!(super::preset_subtitle(&preset, &Default::default()), "10\u{a0}min");
    }
}
