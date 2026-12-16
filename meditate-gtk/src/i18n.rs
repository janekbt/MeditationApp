//! Translation helpers for user-visible strings.
//!
//! `gettext()` re-exports `gettextrs::gettext` under our project's text
//! domain (set up in `main.rs` at startup). Use it everywhere a string
//! would appear on the UI:
//!
//! ```ignore
//! use crate::i18n::gettext;
//! button.set_label(&gettext("Save"));
//! ```
//!
//! `ngettext()` is the plural-aware counterpart. Pass both forms; the
//! locale's `Plural-Forms` header picks. Use it instead of
//! `gettext("X {n} Y").replace(...)` whenever the rendered string
//! varies on a count — `n` may pick a special form (Russian few/many,
//! Polish 1/few/many, Arabic 0/1/2/few/many/other) that a binary
//! singular/plural split would render wrong:
//!
//! ```ignore
//! use crate::i18n::ngettext;
//! let label = ngettext("1 session", "{n} sessions", n as u32)
//!     .replace("{n}", &n.to_string());
//! ```
//!
//! `pgettext("context", "…")` tells a word apart from the same word
//! elsewhere ("Sound" the Preferences page, not a bell's sound).
//!
//! `xgettext` picks up both `gettext("…")` and `ngettext("…","…",…)`
//! call sites automatically when scanning the files listed in
//! `po/POTFILES.in` (`build-aux/update-translations.sh`). Call them
//! unqualified, as above — see the tests below for why.

pub use gettextrs::{gettext, ngettext, pgettext};

/// Guards the gettext catalogue against silent drift. The template is
/// generated inside the GNOME SDK (`build-aux/update-translations.sh`),
/// whose xgettext parses Rust properly but skips path-qualified calls
/// (`crate::i18n::gettext(…)`) and anything inside path-qualified macros
/// (`glib::clone!(…)`). These tests fail if a string would be missed,
/// if a file is missing from POTFILES.in, or if the template is stale.
#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    fn crate_dir() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    use crate::test_src::rust_sources;

    fn relative(path: &Path) -> String {
        path.strip_prefix(crate_dir()).unwrap().to_string_lossy().into_owned()
    }

    /// The source up to its `mod tests`, with `//` comment lines blanked,
    /// so doc examples and these tests' own messages don't count as call
    /// sites.
    fn code_of(text: &str) -> String {
        let end = text.find("#[cfg(test)]\nmod tests").unwrap_or(text.len());
        text[..end]
            .lines()
            .map(|l| if l.trim_start().starts_with("//") { "" } else { l })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Parses a Rust string literal starting at `s[0] == '"'`, returning
    /// its value and the byte length consumed.
    fn string_literal(s: &str) -> (String, usize) {
        let mut value = String::new();
        let mut chars = s.char_indices().skip(1).peekable();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => return (value, i + 1),
                '\\' => match chars.next().unwrap().1 {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    '\\' => value.push('\\'),
                    '"' => value.push('"'),
                    '\'' => value.push('\''),
                    '\n' => {
                        while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    other => panic!("unhandled escape \\{other} in {s:.60}"),
                },
                c => value.push(c),
            }
        }
        panic!("unterminated string literal: {s:.60}");
    }

    fn is_ident(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    /// A msgid as the catalogue keys it: after its context, if any, and
    /// the EOT gettext puts between them.
    fn with_context(context: Option<&str>, msgid: String) -> String {
        match context {
            Some(c) => format!("{c}\u{4}{msgid}"),
            None => msgid,
        }
    }

    /// Every `gettext("…")` / `ngettext("…", "…", n)` / `pgettext("context", "…")`
    /// msgid in `code`, a context in front (`with_context`).
    fn msgids(code: &str) -> Vec<String> {
        let mut out = Vec::new();
        for name in ["gettext(", "ngettext(", "pgettext(", "date_pattern("] {
            for (at, _) in code.match_indices(name) {
                if code[..at].chars().next_back().is_some_and(is_ident) {
                    continue;
                }
                let mut rest = code[at + name.len()..].trim_start();
                if !rest.starts_with('"') {
                    continue; // `fn date_pattern(msgid: &str)` itself
                }
                let forms = if name == "gettext(" || name == "date_pattern(" { 1 } else { 2 };
                let mut context = None;
                for form in 0..forms {
                    let (value, len) = string_literal(rest);
                    if name == "pgettext(" && form == 0 {
                        context = Some(value);
                    } else {
                        out.push(with_context(context.as_deref(), value));
                    }
                    rest = rest[len..].trim_start().trim_start_matches(',').trim_start();
                }
            }
        }
        out
    }

    /// Byte length of the bracketed group `s` starts with, up to but not
    /// including its closing bracket. Skips brackets inside strings.
    fn group_len(s: &str) -> usize {
        let (mut depth, mut i) = (0usize, 0usize);
        while i < s.len() {
            match s.as_bytes()[i] {
                b'"' => i += string_literal(&s[i..]).1 - 1,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        i
    }

    /// The entries of a list file under `po/` (POTFILES.in, LINGUAS).
    fn listed(name: &str) -> Vec<String> {
        std::fs::read_to_string(crate_dir().join("po").join(name))
            .unwrap()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect()
    }

    fn potfiles() -> BTreeSet<String> {
        listed("POTFILES.in").into_iter().collect()
    }

    /// Every msgid and msgid_plural in the template, unescaped.
    fn template_msgids() -> BTreeSet<String> {
        let pot = std::fs::read_to_string(crate_dir().join("po/meditate.pot")).unwrap();
        let mut out = BTreeSet::new();
        let mut current: Option<String> = None;
        let mut context: Option<String> = None;
        for line in pot.lines() {
            let quoted = if let Some(r) = line.strip_prefix("msgctxt ") {
                out.extend(current.take());
                context = Some(string_literal(r).0);
                continue;
            } else if let Some(r) = line.strip_prefix("msgid_plural ") {
                out.extend(current.take());
                current = Some(String::new());
                r
            } else if let Some(r) = line.strip_prefix("msgid ") {
                out.extend(current.take());
                current = Some(with_context(context.take().as_deref(), String::new()));
                r
            } else if line.starts_with('"') {
                line
            } else {
                out.extend(current.take());
                continue;
            };
            if let Some(cur) = current.as_mut() {
                cur.push_str(&string_literal(quoted).0);
            }
        }
        out.extend(current);
        out
    }

    #[test]
    fn scanner_reads_rust_literals_like_the_compiler() {
        let code = "x(gettext(\"a \\\"b\\\"\")); y = ngettext(\n    \"one \\\n     line\",\n    \"{n} lines\",\n    n);";
        assert_eq!(msgids(code), ["a \"b\"", "one line", "{n} lines"]);
        assert_eq!(msgids("pgettext(\"page\", \"x\")"), ["page\u{4}x"], "keyed with its context");
    }

    #[test]
    fn every_file_with_translatable_strings_is_in_potfiles() {
        let listed = potfiles();
        let mut missing: Vec<String> = rust_sources()
            .iter()
            .filter(|(_, src)| !msgids(&code_of(src)).is_empty())
            .map(|(path, _)| path.clone())
            .filter(|p| !listed.contains(p))
            .collect();
        for entry in std::fs::read_dir(crate_dir().join("data/ui")).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let rel = relative(&path);
            if (text.contains("_(\"") || text.contains("translatable=\"yes\""))
                && !listed.contains(&rel)
            {
                missing.push(rel);
            }
        }
        assert!(missing.is_empty(), "add to po/POTFILES.in: {missing:?}");
    }

    #[test]
    fn no_gettext_call_is_path_qualified() {
        let offenders: Vec<String> = rust_sources()
            .iter()
            .filter(|(_, src)| {
                let code = code_of(src);
                code.contains("::gettext(") || code.contains("::ngettext(") || code.contains("::pgettext(")
            })
            .map(|(path, _)| path.clone())
            .collect();
        assert!(
            offenders.is_empty(),
            "xgettext skips `path::gettext(…)`; import it and call `gettext(…)`: {offenders:?}",
        );
    }

    #[test]
    fn no_gettext_call_sits_inside_a_path_qualified_macro() {
        let mut offenders = Vec::new();
        for (path, src) in rust_sources() {
            let code = code_of(src);
            for (at, _) in code.match_indices("!(") {
                let head = &code[..at];
                let name_start = head.trim_end_matches(is_ident).len();
                if !head[..name_start].ends_with("::") {
                    continue;
                }
                let body = &code[at + 1..];
                let i = group_len(body);
                if !msgids(&body[..i]).is_empty() {
                    let line = head.lines().count();
                    offenders.push(format!("{path}:{line}"));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "xgettext skips strings inside `path::macro!(…)`; import the macro \
             (e.g. `use glib::clone;` then `clone!(…)`): {offenders:?}",
        );
    }

    /// A language's singular form can cover more counts than 1 (Russian
    /// uses it for 21, 31, …), so its translation carries `{n}` too. A call
    /// that doesn't fill `{n}` in would show "1" for those counts, or a
    /// literal "{n}".
    #[test]
    fn every_plural_count_is_filled_in() {
        let mut offenders = Vec::new();
        for (path, src) in rust_sources() {
            let code = code_of(src);
            for (at, _) in code.match_indices("ngettext(") {
                if code[..at].chars().next_back().is_some_and(is_ident) {
                    continue;
                }
                let open = at + "ngettext".len();
                let args = &code[open..open + group_len(&code[open..])];
                if !msgids(&format!("ngettext{args})"))[1].contains("{n}") {
                    continue;
                }
                let after = code[open + group_len(&code[open..]) + 1..].trim_start();
                if !after.starts_with(".replace(\"{n}\"") {
                    let line = code[..at].lines().count();
                    offenders.push(format!("{path}:{line}"));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "ngettext(…) result needs .replace(\"{{n}}\", …): {offenders:?}",
        );
    }

    #[test]
    fn template_contains_every_translatable_string() {
        let template = template_msgids();
        let missing: BTreeSet<String> = rust_sources()
            .iter()
            .flat_map(|(_, src)| msgids(&code_of(src)))
            .filter(|m| !template.contains(m))
            .collect();
        assert!(
            missing.is_empty(),
            "{} strings missing from po/meditate.pot — run \
             build-aux/update-translations.sh: {missing:#?}",
            missing.len(),
        );
    }

    /// Which plural form each language uses for `n` — the `Plural-Forms`
    /// rule of its po file, written out.
    fn plural_form(lang: &str, n: u32) -> usize {
        let (m10, m100) = (n % 10, n % 100);
        match lang {
            "de" | "es" | "it" | "nl" => usize::from(n != 1),
            "fr" | "pt_BR" => usize::from(n > 1),
            "zh_CN" => 0,
            "pl" if n == 1 => 0,
            "ru" if m10 == 1 && m100 != 11 => 0,
            "pl" | "ru" if (2..=4).contains(&m10) && !(12..=14).contains(&m100) => 1,
            "pl" | "ru" => 2,
            other => panic!("add the plural rule for {other} to plural_form()"),
        }
    }

    /// Every live entry of a po file as its (keyword, text) fields, with
    /// each `#:` reference line as a ("#:", refs) field.
    /// Fuzzy entries are left out: msgfmt drops them, so they don't
    /// translate anything at runtime.
    fn po_entries(po: &str) -> Vec<Vec<(String, String)>> {
        let mut out = Vec::new();
        let live = |e: &&str| {
            !e.contains("\n#~ ") && !e.starts_with("#~ ")
                && !e.lines().any(|l| l.starts_with("#,") && l.contains("fuzzy"))
        };
        for entry in po.split("\n\n").filter(live) {
            let mut fields: Vec<(String, String)> = Vec::new();
            for line in entry.lines() {
                if let Some(refs) = line.strip_prefix("#: ") {
                    fields.push(("#:".to_string(), refs.to_string()));
                    continue;
                }
                if let Some((key, rest)) = line.split_once(' ') {
                    if key.starts_with("msg") && rest.starts_with('"') {
                        fields.push((key.to_string(), string_literal(rest).0));
                        continue;
                    }
                }
                if line.starts_with('"') {
                    if let Some(last) = fields.last_mut() {
                        last.1.push_str(&string_literal(line).0);
                    }
                }
            }
            out.push(fields);
        }
        out
    }

    fn languages() -> Vec<String> {
        listed("LINGUAS")
    }

    /// The Language row offers exactly English and the bundled catalogs.
    #[test]
    fn every_linux_translation_can_be_picked() {
        let offered: Vec<&str> = meditate_core::settings_keys::LANGUAGES.iter().map(|(c, _)| *c).collect();
        let mut bundled = languages();
        bundled.insert(0, "en".into());
        assert_eq!(offered, bundled);
    }

    /// The value of `key` in one po entry.
    fn field(fields: &[(String, String)], key: &str) -> Option<String> {
        fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    /// Every plural translation of a po file: (msgid, msgid_plural, msgstr[i]).
    fn plural_translations(po: &str) -> Vec<(String, String, Vec<String>)> {
        let mut out = Vec::new();
        for fields in po_entries(po) {
            if let (Some(id), Some(plural)) = (field(&fields, "msgid"), field(&fields, "msgid_plural")) {
                let forms = (0..).map_while(|i| field(&fields, &format!("msgstr[{i}]"))).collect();
                out.push((id, plural, forms));
            }
        }
        out
    }

    /// A form used for any count other than 1 (Russian 21, French 0, …)
    /// must show the count, or those counts render a wrong "1".
    #[test]
    fn plural_forms_for_several_counts_show_the_count() {
        let mut offenders = Vec::new();
        for lang in languages() {
            let lang = lang.as_str();
            let po = std::fs::read_to_string(crate_dir().join(format!("po/{lang}.po"))).unwrap();
            for (id, plural, forms) in plural_translations(&po) {
                if !plural.contains("{n}") {
                    continue;
                }
                for (i, form) in forms.iter().enumerate() {
                    let several = (0..1000).any(|n| n != 1 && plural_form(lang, n) == i);
                    if several && !form.is_empty() && !form.contains("{n}") {
                        offenders.push(format!("{lang}: {id:?} msgstr[{i}] = {form:?}"));
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "put {{n}} in these forms: {offenders:#?}");
    }

    /// The date patterns (`format::short_date`, `format::heatmap_date`)
    /// in every language: a valid GLib pattern with an unpadded day,
    /// the year exactly when English has one, day before month except
    /// in Chinese, which writes year, month, day.
    #[test]
    fn every_language_writes_dates_in_its_own_order() {
        const PATTERNS: [&str; 3] = ["%b %-d", "%b %-d, %Y", "%A, %B %-d"];
        const ALLOWED: [&str; 7] = ["%b", "%B", "%-m", "%-d", "%Y", "%A", "%a"];
        let dt = glib::DateTime::from_local(2025, 10, 9, 12, 0, 0.0).unwrap();
        let mut offenders = Vec::new();
        for (lang, msgstrs) in in_every_language(PATTERNS).into_iter().skip(1) {
            for (id, msgstr) in PATTERNS.into_iter().zip(msgstrs) {
                let at = |specs: &[&str]| specs.iter().filter_map(|c| msgstr.find(c)).min();
                let specs: Vec<&str> = msgstr
                    .match_indices('%')
                    .map(|(i, _)| {
                        let len = if msgstr[i + 1..].starts_with('-') { 3 } else { 2 };
                        msgstr.get(i..i + len).unwrap_or(&msgstr[i..])
                    })
                    .collect();
                let (day, month, year) = (at(&["%-d"]), at(&["%b", "%B", "%-m"]), at(&["%Y"]));
                let ordered = match (day, month) {
                    (Some(d), Some(m)) if lang == "zh_CN" => m < d && year.is_none_or(|y| y < m),
                    (Some(d), Some(m)) => d < m,
                    _ => false,
                };
                let fine = !msgstr.is_empty()
                    && specs.iter().all(|c| ALLOWED.contains(c))
                    && year.is_some() == id.contains("%Y")
                    && ordered
                    && dt.format(&msgstr).is_ok();
                if !fine {
                    offenders.push(format!("{lang}: {id:?} -> {msgstr:?}"));
                }
            }
        }
        assert!(offenders.is_empty(), "date patterns to fix: {offenders:#?}");
    }

    /// Every text of the template, with a translation in every language
    /// (each plural form filled in).
    #[test]
    fn every_language_translates_every_text() {
        let template = template_msgids();
        let mut offenders = Vec::new();
        for lang in languages() {
            let po = std::fs::read_to_string(crate_dir().join(format!("po/{lang}.po"))).unwrap();
            let translated: BTreeSet<String> = po_entries(&po)
                .into_iter()
                .filter(|f| {
                    let strs: Vec<_> = f.iter().filter(|(k, _)| k.starts_with("msgstr")).collect();
                    !strs.is_empty() && strs.iter().all(|(_, v)| !v.is_empty())
                })
                .flat_map(|f| {
                    let context = f.iter().find(|(k, _)| k == "msgctxt").map(|(_, v)| v.clone());
                    f.into_iter().filter(|(k, _)| k.starts_with("msgid")).map(move |(_, v)| with_context(context.as_deref(), v))
                })
                .collect();
            for id in template.iter().filter(|id| !id.is_empty()) {
                if !translated.contains(id) {
                    offenders.push(format!("{lang}: {id:?}"));
                }
            }
        }
        assert!(offenders.is_empty(), "translate these: {offenders:#?}");
    }

    /// No text and no translation uses the long dash. The published
    /// release notes (references below `<releases>` in the metainfo)
    /// stay as they shipped.
    #[test]
    fn no_text_uses_the_long_dash() {
        let metainfo = "data/io.github.janekbt.Meditate.metainfo.xml.in";
        let releases = std::fs::read_to_string(crate_dir().join(metainfo))
            .unwrap()
            .lines()
            .position(|l| l.contains("<releases>"))
            .unwrap()
            + 1;
        let release_note = |r: &str| {
            r.strip_prefix(metainfo)
                .and_then(|l| l.strip_prefix(':')?.parse::<usize>().ok())
                .is_some_and(|line| line > releases)
        };
        let mut offenders = Vec::new();
        let files = std::iter::once("po/meditate.pot".to_string())
            .chain(languages().into_iter().map(|l| format!("po/{l}.po")));
        for file in files {
            let po = std::fs::read_to_string(crate_dir().join(&file)).unwrap();
            for fields in po_entries(&po) {
                let refs: Vec<&str> = fields.iter().filter(|(k, _)| k == "#:").flat_map(|(_, v)| v.split(' ')).collect();
                if !refs.is_empty() && refs.iter().all(|r| release_note(r)) {
                    continue;
                }
                for (key, text) in &fields {
                    if key.starts_with("msg") && text.contains('—') {
                        offenders.push(format!("{file}: {text:?}"));
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "use a comma or colon: {offenders:#?}");
    }

    /// Texts that showed English in every language, or a fixed unit.
    #[test]
    fn visible_text_goes_through_translation() {
        let code: String = rust_sources().iter().map(|(_, src)| code_of(src)).collect();
        for literal in [
            "Notification::new(\"Meditation Complete\"",
            "\"Session: {}\"",
            "with_content(\"Meditating\"",
            "Some(\"CSV files\")",
            "(up to {} for this duration)",
            "\"{val}s\"",
            "\"{secs:.1}s\"",
            "\"{streak}d\"",
            "gettext(\"{duration} · 1 session\")",
        ] {
            assert!(!code.contains(literal), "{literal}");
        }
    }

    /// `ids` as English and every catalog shows them: (language, texts).
    fn in_every_language<const N: usize>(ids: [&str; N]) -> Vec<(String, [String; N])> {
        let mut out = vec![("en".to_string(), ids.map(String::from))];
        for lang in languages() {
            let po = std::fs::read_to_string(crate_dir().join(format!("po/{lang}.po"))).unwrap();
            let entries = po_entries(&po);
            let texts = ids.map(|id| entries.iter()
                .find(|f| field(f, "msgid").as_deref() == Some(id))
                .and_then(|f| field(f, "msgstr"))
                .unwrap_or_else(|| panic!("{lang}: no {id:?}")));
            out.push((lang, texts));
        }
        out
    }

    /// The font sizes the layout tests measure: normal and Large Text.
    const SIZES: [&str; 2] = ["11", "13.75"];

    /// libadwaita sizes a toast's height for its title's one-line width,
    /// then narrows it to the window: a long message spilled out of its
    /// bar (2026-12-10). A name with no space widened the page, and Undo
    /// beside it was cut (2026-11-11).
    #[test]
    fn a_long_message_stays_inside_its_bar() {
        const NAME: &str = "\u{201e}Testmusteraaaaaaaaaaaaaaaaaaaaaaaaaa\u{201c} gel\u{f6}scht";
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            let mut texts: Vec<String> = in_every_language(["Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage."])
                .into_iter().map(|(_, [text])| text).collect();
            texts.extend(["Session saved".to_string(), NAME.to_string()]);
            let laid_out = |toast: adw::Toast, width: i32| {
                let overlay = adw::ToastOverlay::new();
                overlay.set_child(Some(&gtk::Box::new(gtk::Orientation::Vertical, 0)));
                let title = toast.custom_title().and_downcast::<gtk::Label>().expect("a wrapping title");
                overlay.add_toast(toast);
                crate::gtk_test::lay_out(&overlay, width);
                (overlay, title)
            };
            for points in SIZES {
                crate::gtk_test::with_font(points, || {
                    for width in [360, 600, 1000] {
                        for text in &texts {
                            let (_overlay, title) = laid_out(crate::db::plain_toast(text.as_str()), width);
                            assert!(crate::gtk_test::shows_whole(&title), "{points} pt, {width} px: {text:?} spills out");
                        }
                        let (overlay, title) = laid_out(crate::db::button_toast(NAME, "Undo"), width);
                        assert!(crate::gtk_test::shows_whole(&title), "{points} pt, {width} px: the name beside Undo spills out");
                        let undo = crate::gtk_test::button_in(&overlay, "Undo");
                        let label = undo.child().and_downcast::<gtk::Label>().expect("a text button");
                        assert!(crate::gtk_test::right_edge(&undo, &overlay) <= width as f32 && crate::gtk_test::shows_whole(&label),
                            "{points} pt, {width} px: Undo cut");
                    }
                });
            }
        });
    }

    /// Where `label`'s text sits, vertically, in `root`: its middle.
    fn text_middle(label: &gtk::Label, root: &impl gtk::prelude::IsA<gtk::Widget>) -> f32 {
        use gtk::prelude::*;
        let top = label.compute_bounds(root).expect("laid out").y() + label.layout_offsets().1 as f32;
        let (_, text) = label.layout().pixel_extents();
        (top + text.y() as f32 + text.height() as f32 / 2.0).round()
    }

    /// The mode switch showed "Box-Atmu…" in German at 360 px, and six
    /// more languages were cut (2026-12-10).
    #[test]
    fn the_mode_switch_fits_a_phone_in_every_language() {
        crate::gtk_test::run(|| {
            use gtk::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (_app, _window, view) = crate::gtk_test::timer_host();
            let group = view.imp().mode_toggle_group.get();
            let labels: Vec<gtk::Label> = crate::gtk_test::widgets_in(&group).into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok()).collect();
            assert_eq!(labels.len(), 3, "one label per mode");
            let languages = in_every_language(["Timer", "Guided", "Box Breath"]);
            for points in SIZES {
                crate::gtk_test::with_font(points, || {
                    for (lang, texts) in &languages {
                        for (label, text) in labels.iter().zip(texts) {
                            label.set_label(text);
                        }
                        crate::gtk_test::lay_out(&view, 360);
                        assert!(crate::gtk_test::right_edge(&group, &view) <= 360.0, "{lang}, {points} pt: the switch is wider than the window");
                        let widths: Vec<i32> = labels.iter().map(|l| l.parent().expect("a field").width()).collect();
                        assert!(widths.iter().all(|w| (w - widths[0]).abs() <= 1), "{lang}, {points} pt: fields {widths:?}");
                        for label in &labels {
                            assert!(crate::gtk_test::shows_whole(label), "{lang}, {points} pt: {:?} cut", label.label());
                            assert_eq!(text_middle(label, &group), text_middle(&labels[0], &group),
                                "{lang}, {points} pt: {:?} not centred", label.label());
                        }
                    }
                });
            }
        });
    }

    /// Editor titles beside Cancel and Save were cut at 360 px in five
    /// languages, and the session editor had a close button as well
    /// (2026-12-10).
    #[test]
    fn editor_titles_fit_a_phone_in_every_language() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let check = |root: &gtk::Widget, ids: [&str; 3]| {
                let header = crate::gtk_test::widgets_in(root).into_iter()
                    .find_map(|w| w.downcast::<adw::HeaderBar>().ok()).expect("a header");
                assert!(!header.shows_start_title_buttons() && !header.shows_end_title_buttons(),
                    "{ids:?}: Cancel closes, no window buttons beside it");
                let title = header.title_widget().and_downcast::<gtk::Label>().expect("a title that wraps");
                let (cancel, save) = (crate::gtk_test::button_in(&header, ids[0]), crate::gtk_test::button_in(&header, ids[1]));
                let languages = in_every_language(ids);
                for points in SIZES {
                    crate::gtk_test::with_font(points, || {
                        for (lang, texts) in &languages {
                            cancel.set_label(&texts[0]);
                            save.set_label(&texts[1]);
                            title.set_label(&texts[2]);
                            crate::gtk_test::lay_out(&header, 360);
                            assert!(crate::gtk_test::shows_whole(&title), "{lang}, {points} pt: {:?} cut", texts[2]);
                            let left = |w: &gtk::Widget| w.compute_bounds(&header).expect("laid out").x();
                            let edge = |w: &gtk::Widget| crate::gtk_test::right_edge(w, &header);
                            assert!(edge(cancel.upcast_ref()) <= left(title.upcast_ref()) && edge(title.upcast_ref()) <= left(save.upcast_ref())
                                && edge(save.upcast_ref()) <= 360.0, "{lang}, {points} pt: {:?} not between Cancel and Save in 360 px", texts[2]);
                            let text = title.text();
                            for line in title.layout().lines_readonly().iter().skip(1) {
                                let split = &text[..line.start_index() as usize];
                                assert!(split.ends_with(' ') || lang == "zh_CN", "{lang}, {points} pt: {:?} split inside a word", texts[2]);
                            }
                        }
                    });
                }
            };
            let (app, window) = crate::gtk_test::log_host();
            let id = crate::gtk_test::add_session(&app, "2026-12-01T07:00:00", 600, None, None);
            window.log_view().refresh();
            window.log_view().imp().show_edit_dialog(id);
            check(window.visible_dialog().expect("the editor").upcast_ref(), ["_Cancel", "_Save", "Edit Session"]);
            window.visible_dialog().unwrap().force_close();
            window.log_view().show_add_dialog();
            check(window.visible_dialog().expect("the editor").upcast_ref(), ["_Cancel", "_Add", "Add Session"]);
            window.visible_dialog().unwrap().force_close();
            let mine = app.with_db(meditate_core::db::list_vibration_patterns_from_db).unwrap().unwrap()
                .into_iter().find(|p| p.name == "Mine A").expect("a pattern of the user's");
            for (initial, ids) in [(None, ["Cancel", "Save", "New pattern"]), (Some(mine), ["Cancel", "Save", "Edit pattern"])] {
                let nav = crate::gtk_test::nav_view("Patterns");
                crate::vibration_editor::push_pattern_editor(&nav, &app, initial, |_, _| {});
                check(nav.visible_page().expect("the editor").upcast_ref(), ids);
            }
        });
    }
}
