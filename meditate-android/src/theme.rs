//! Accent theming: rebuild `MaterialPalette.schemes` from the picked
//! accent. The Material lib's `schemes` is an `in` property, the
//! intended theming hook. Blue is the shipped baseline verbatim, the
//! other fixed accents are Material's tonal-spot scheme from their
//! seed (every role, surfaces included), System is the phone's own.

use material_colors::{
    color::Rgb,
    dynamic_color::{Platform, SpecVersion},
    hct::Hct,
    scheme::variant::SchemeTonalSpot,
};
use slint::Color;

use crate::MaterialSchemes;

/// Accent catalogue: (name, seed). Index 0 is the baseline blue,
/// whose seed is unused: it restores the shipped schemes. The seeds
/// are the swatches the HSL approximation used to show, so each
/// accent keeps its hue.
pub const ACCENTS: &[(&str, u32)] = &[
    ("Blue", 0xff44_5e91),
    ("Green", 0xff32_8c50),
    ("Teal", 0xff32_8c8c),
    ("Purple", 0xff66_328c),
    ("Rose", 0xff8c_3241),
    ("Amber", 0xff8c_6e32),
];

/// HSL → Color. h in degrees, s/l in 0..=1.
fn hsl(h: f32, s: f32, l: f32) -> Color {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to8 = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_rgb_u8(to8(r1), to8(g1), to8(b1))
}

/// Swatch colour for the Preferences picker circle: the light primary
/// of the scheme picking `accent` would show.
pub fn swatch(baseline: &MaterialSchemes, accent: Accent, system: Option<&MaterialSchemes>) -> Color {
    accent_schemes(baseline, accent, system).light.primary
}

/// The seed of a fixed accent other than the shipped Blue.
fn fixed_seed(accent: Accent) -> Option<u32> {
    match accent {
        Accent::Fixed(idx) if idx > 0 && idx < ACCENTS.len() => Some(ACCENTS[idx].1),
        _ => None,
    }
}

/// The Log's sixteen label colours for one mode, from that mode's
/// primary: places 0..8 turn its hue in 45 degree steps at its own
/// saturation and lightness; places 8..16 are turned a further 22.5
/// degrees and moved away from the card (darker in light mode,
/// lighter in dark mode) so label text stays readable.
pub fn label_palette(primary: Color, dark: bool) -> [Color; 16] {
    let (h, s, l) = to_hsl(primary);
    let l2 = if dark { l + 0.45 * (1.0 - l) } else { l * 0.7 };
    std::array::from_fn(|i| match i {
        0 => primary,
        1..8 => hsl(h + 45.0 * i as f32, s, l),
        _ => hsl(h + 22.5 + 45.0 * (i - 8) as f32, s, l2),
    })
}

/// Color -> HSL, h in degrees, s/l in 0..=1 (inverse of `hsl`).
fn to_hsl(c: Color) -> (f32, f32, f32) {
    let [r, g, b] = [c.red(), c.green(), c.blue()].map(|v| f32::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.0);
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if max == r {
        (g - b) / d
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (60.0 * h, d / (1.0 - (2.0 * l - 1.0).abs()), l)
}

/// The accent picked in Preferences: the system's colour scheme or
/// one of `ACCENTS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    System,
    Fixed(usize),
}

/// The accent a stored `android_accent` value stands for. A pick
/// made since System exists is stored as `system` or `+N`; a plain
/// `N` (or no value) is from before, and turns into System where the
/// phone has a scheme.
pub fn picked_accent(stored: &str, has_system: bool) -> Accent {
    let fixed = |n: &str| Accent::Fixed(n.parse().ok().filter(|&i| i < ACCENTS.len()).unwrap_or(0));
    match stored.strip_prefix('+') {
        Some(n) => fixed(n),
        None if has_system => Accent::System,
        None => fixed(stored),
    }
}

/// The value to store for `accent`. The previous release reads `+N`
/// as N and `system` as Blue.
pub fn stored_value(accent: Accent) -> String {
    match accent {
        Accent::System => "system".to_string(),
        Accent::Fixed(i) => format!("+{i}"),
    }
}

/// The English key an accent is named by (`Tr.accent-name`).
pub fn accent_key(accent: Accent) -> &'static str {
    match accent {
        Accent::System => "System",
        Accent::Fixed(i) => ACCENTS[i].0,
    }
}

/// The picker's circles, in order.
pub fn accent_row(has_system: bool) -> Vec<Accent> {
    has_system
        .then_some(Accent::System)
        .into_iter()
        .chain((0..ACCENTS.len()).map(Accent::Fixed))
        .collect()
}

/// The circle `stored` rings in the row for `has_system`.
pub fn accent_ring(stored: &str, has_system: bool) -> usize {
    let picked = picked_accent(stored, has_system);
    accent_row(has_system).iter().position(|a| *a == picked).unwrap_or(0)
}

/// The Material 3 roles Android 14+ reports, as `(MaterialScheme field,
/// light resource, dark resource)`. Inverse roles come from the
/// tonal palettes, the surface tint is the primary; shadow and scrim
/// have no system colour.
macro_rules! system_roles {
    ($m:ident) => {
        $m! {
            primary primary "system_primary_light" "system_primary_dark";
            surfaceTint surface_tint "system_primary_light" "system_primary_dark";
            onPrimary on_primary "system_on_primary_light" "system_on_primary_dark";
            primaryContainer primary_container "system_primary_container_light" "system_primary_container_dark";
            onPrimaryContainer on_primary_container "system_on_primary_container_light" "system_on_primary_container_dark";
            secondary secondary "system_secondary_light" "system_secondary_dark";
            onSecondary on_secondary "system_on_secondary_light" "system_on_secondary_dark";
            secondaryContainer secondary_container "system_secondary_container_light" "system_secondary_container_dark";
            onSecondaryContainer on_secondary_container "system_on_secondary_container_light" "system_on_secondary_container_dark";
            tertiary tertiary "system_tertiary_light" "system_tertiary_dark";
            onTertiary on_tertiary "system_on_tertiary_light" "system_on_tertiary_dark";
            tertiaryContainer tertiary_container "system_tertiary_container_light" "system_tertiary_container_dark";
            onTertiaryContainer on_tertiary_container "system_on_tertiary_container_light" "system_on_tertiary_container_dark";
            error error "system_error_light" "system_error_dark";
            onError on_error "system_on_error_light" "system_on_error_dark";
            errorContainer error_container "system_error_container_light" "system_error_container_dark";
            onErrorContainer on_error_container "system_on_error_container_light" "system_on_error_container_dark";
            background background "system_background_light" "system_background_dark";
            onBackground on_background "system_on_background_light" "system_on_background_dark";
            surface surface "system_surface_light" "system_surface_dark";
            onSurface on_surface "system_on_surface_light" "system_on_surface_dark";
            surfaceVariant surface_variant "system_surface_variant_light" "system_surface_variant_dark";
            onSurfaceVariant on_surface_variant "system_on_surface_variant_light" "system_on_surface_variant_dark";
            outline outline "system_outline_light" "system_outline_dark";
            outlineVariant outline_variant "system_outline_variant_light" "system_outline_variant_dark";
            inverseSurface inverse_surface "system_neutral1_800" "system_neutral1_100";
            inverseOnSurface inverse_on_surface "system_neutral1_50" "system_neutral1_800";
            inversePrimary inverse_primary "system_accent1_200" "system_accent1_600";
            primaryFixed primary_fixed "system_primary_fixed" "system_primary_fixed";
            onPrimaryFixed on_primary_fixed "system_on_primary_fixed" "system_on_primary_fixed";
            primaryFixedDim primary_fixed_dim "system_primary_fixed_dim" "system_primary_fixed_dim";
            onPrimaryFixedVariant on_primary_fixed_variant "system_on_primary_fixed_variant" "system_on_primary_fixed_variant";
            secondaryFixed secondary_fixed "system_secondary_fixed" "system_secondary_fixed";
            onSecondaryFixed on_secondary_fixed "system_on_secondary_fixed" "system_on_secondary_fixed";
            secondaryFixedDim secondary_fixed_dim "system_secondary_fixed_dim" "system_secondary_fixed_dim";
            onSecondaryFixedVariant on_secondary_fixed_variant "system_on_secondary_fixed_variant" "system_on_secondary_fixed_variant";
            tertiaryFixed tertiary_fixed "system_tertiary_fixed" "system_tertiary_fixed";
            onTertiaryFixed on_tertiary_fixed "system_on_tertiary_fixed" "system_on_tertiary_fixed";
            tertiaryFixedDim tertiary_fixed_dim "system_tertiary_fixed_dim" "system_tertiary_fixed_dim";
            onTertiaryFixedVariant on_tertiary_fixed_variant "system_on_tertiary_fixed_variant" "system_on_tertiary_fixed_variant";
            surfaceDim surface_dim "system_surface_dim_light" "system_surface_dim_dark";
            surfaceBright surface_bright "system_surface_bright_light" "system_surface_bright_dark";
            surfaceContainerLowest surface_container_lowest "system_surface_container_lowest_light" "system_surface_container_lowest_dark";
            surfaceContainerLow surface_container_low "system_surface_container_low_light" "system_surface_container_low_dark";
            surfaceContainer surface_container "system_surface_container_light" "system_surface_container_dark";
            surfaceContainerHigh surface_container_high "system_surface_container_high_light" "system_surface_container_high_dark";
            surfaceContainerHighest surface_container_highest "system_surface_container_highest_light" "system_surface_container_highest_dark";
        }
    };
}

macro_rules! define_system_schemes {
    ($($material:ident $method:ident $light:literal $dark:literal;)*) => {
        /// `baseline` with every role the system reports, `None` unless it
        /// reports all of them; shadow and scrim stay as shipped.
        pub fn system_schemes(
            baseline: &MaterialSchemes,
            mut lookup: impl FnMut(&str) -> Option<Color>,
        ) -> Option<MaterialSchemes> {
            let mut schemes = baseline.clone();
            $(
                schemes.light.$material = lookup($light)?;
                schemes.dark.$material = lookup($dark)?;
            )*
            Some(schemes)
        }
    };
}
system_roles!(define_system_schemes);

/// The scheme for `accent`: Blue is the shipped baseline verbatim,
/// the other colours are the tonal-spot scheme from their seed, and
/// System is the phone's (from `system_schemes`).
pub fn accent_schemes(baseline: &MaterialSchemes, accent: Accent, system: Option<&MaterialSchemes>) -> MaterialSchemes {
    match (accent, system, fixed_seed(accent)) {
        (Accent::System, Some(system), _) => system.clone(),
        (_, _, Some(seed)) => tonal_spot(seed),
        _ => baseline.clone(),
    }
}

fn rgb(a: Rgb) -> Color {
    Color::from_rgb_u8(a.red, a.green, a.blue)
}

macro_rules! define_tonal_spot {
    ($($material:ident $method:ident $light:literal $dark:literal;)*) => {
        /// Material's tonal-spot scheme from `seed` (0xAARRGGBB), 2025 spec
        /// as Android 16 uses it, phone, standard contrast; light and dark.
        pub fn tonal_spot(seed: u32) -> MaterialSchemes {
            let seed = Hct::new(Rgb::from_u32(seed));
            let scheme = |dark| {
                let m = SchemeTonalSpot::with_spec(seed, dark, None, SpecVersion::Spec2025, Platform::Phone).scheme;
                crate::MaterialScheme {
                    $($material: rgb(m.$method()),)*
                    shadow: rgb(m.shadow()),
                    scrim: rgb(m.scrim()),
                }
            };
            MaterialSchemes { light: scheme(false), dark: scheme(true) }
        }
    };
}
system_roles!(define_tonal_spot);

macro_rules! define_system_names {
    ($($material:ident $method:ident $light:literal $dark:literal;)*) => {
        /// The `android` colour resources `system_schemes` asks for.
        pub const SYSTEM_COLOR_NAMES: &[&str] = &[$($light, $dark),*];
    };
}
system_roles!(define_system_names);

#[cfg(test)]
mod tests {
    use super::*;

    fn hue_and_lightness(c: Color) -> (f32, f32) {
        let (r, g, b) = (c.red() as f32 / 255.0, c.green() as f32 / 255.0, c.blue() as f32 / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = if d == 0.0 { 0.0 }
            else if max == r { 60.0 * ((g - b) / d).rem_euclid(6.0) }
            else if max == g { 60.0 * ((b - r) / d + 2.0) }
            else { 60.0 * ((r - g) / d + 4.0) };
        (h, (max + min) / 2.0)
    }

    fn assert_hue(c: Color, want: f32) {
        let (h, _) = hue_and_lightness(c);
        let off = (h - want).rem_euclid(360.0);
        assert!(off.min(360.0 - off) < 3.0, "hue {h}, want {want}");
    }

    #[test]
    fn label_colours_start_at_the_accent_and_step_round_the_wheel() {
        let light_primary = hsl(140.0, 0.48, 0.37);
        let dark_primary = hsl(140.0, 0.48, 0.78);
        let light = label_palette(light_primary, false);
        let dark = label_palette(dark_primary, true);
        assert_eq!(light[0], light_primary);
        assert_eq!(dark[0], dark_primary);
        let hues = [140.0, 185.0, 230.0, 275.0, 320.0, 5.0, 50.0, 95.0];
        for (k, want) in hues.iter().enumerate() {
            for p in [&light, &dark] {
                assert_hue(p[k], *want);
                assert_hue(p[k + 8], want + 22.5);
            }
            let l = |c| hue_and_lightness(c).1;
            assert!(l(light[k + 8]) < l(light[k]) - 0.05, "place {} not darker in light mode", k + 8);
            assert!(l(dark[k]) > l(light[k]) + 0.05, "place {k} not lighter in dark mode");
            assert!(l(dark[k + 8]) > l(dark[k]) + 0.03, "place {} not lighter in dark mode", k + 8);
        }
    }

    #[test]
    fn catalogue_has_six_named_accents_blue_first() {
        assert_eq!(ACCENTS.len(), 6);
        assert_eq!(ACCENTS[0].0, "Blue");
    }

    #[test]
    fn a_missing_pick_is_system_where_the_system_has_a_scheme() {
        assert_eq!(picked_accent("", true), Accent::System);
    }

    #[test]
    fn a_missing_pick_is_blue_without_a_system_scheme() {
        assert_eq!(picked_accent("", false), Accent::Fixed(0));
    }

    #[test]
    fn the_system_circle_comes_first_only_with_a_system_scheme() {
        use Accent::*;
        let fixed = [Fixed(0), Fixed(1), Fixed(2), Fixed(3), Fixed(4), Fixed(5)];
        assert_eq!(accent_row(false), fixed);
        let mut with_system = vec![System];
        with_system.extend(fixed);
        assert_eq!(accent_row(true), with_system);
    }

    #[test]
    fn picking_stores_values_the_previous_release_reads() {
        assert_eq!(stored_value(Accent::System), "system");
        assert_eq!(stored_value(Accent::Fixed(1)), "+1");
        // The previous release reads with `parse().unwrap_or(0)`.
        assert_eq!("+1".parse::<usize>(), Ok(1));
        assert!("system".parse::<usize>().is_err());
        assert_eq!(picked_accent("+1", true), Accent::Fixed(1));
        assert_eq!(picked_accent("system", true), Accent::System);
    }

    #[test]
    fn a_synced_old_pick_reads_like_an_old_pick() {
        assert_eq!(picked_accent("2", false), Accent::Fixed(2));
        assert_eq!(picked_accent("2", true), Accent::System);
    }

    #[test]
    fn a_system_pick_shows_blue_without_a_system_scheme() {
        let picked = picked_accent("system", false);
        assert_eq!(picked, Accent::Fixed(0));
        assert_eq!(accent_row(false).iter().position(|a| *a == picked), Some(0));
    }

    #[test]
    fn an_old_pick_is_system_where_the_system_has_a_scheme() {
        for old in ["0", "4", "9", "x"] {
            assert_eq!(picked_accent(old, true), Accent::System, "{old}");
        }
    }

    #[test]
    fn a_pick_made_now_is_kept() {
        assert_eq!(picked_accent("+2", true), Accent::Fixed(2));
        assert_eq!(picked_accent("+0", true), Accent::Fixed(0));
        assert_eq!(picked_accent("+2", false), Accent::Fixed(2));
        assert_eq!("+2".parse::<usize>(), Ok(2));
    }

    #[test]
    fn an_old_pick_below_android_14_keeps_its_colour() {
        assert_eq!(picked_accent("4", false), Accent::Fixed(4));
        assert_eq!(picked_accent("9", false), Accent::Fixed(0));
        assert_eq!(picked_accent("+9", true), Accent::Fixed(0));
    }

    /// A distinct colour per resource name.
    fn fake(name: &str) -> Color {
        let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
        Color::from_argb_encoded(0xff00_0000 | (h & 0x00ff_ffff))
    }

    fn read(baseline: &MaterialSchemes, lookup: impl Fn(&str) -> Option<Color>) -> Option<MaterialSchemes> {
        system_schemes(baseline, lookup)
    }

    #[test]
    fn the_system_scheme_takes_every_role_from_the_system() {
        let mut baseline = MaterialSchemes::default();
        baseline.light.shadow = Color::from_rgb_u8(1, 2, 3);
        baseline.dark.scrim = Color::from_rgb_u8(4, 5, 6);
        let s = read(&baseline, |n| Some(fake(n))).expect("all roles reported");
        assert_eq!(s.light.primary, fake("system_primary_light"));
        assert_eq!(s.dark.primary, fake("system_primary_dark"));
        assert_eq!(s.light.surfaceTint, fake("system_primary_light"));
        assert_eq!(s.light.onSurfaceVariant, fake("system_on_surface_variant_light"));
        assert_eq!(s.dark.surfaceContainerHighest, fake("system_surface_container_highest_dark"));
        assert_eq!(s.light.inverseSurface, fake("system_neutral1_800"));
        assert_eq!(s.light.inverseOnSurface, fake("system_neutral1_50"));
        assert_eq!(s.dark.inverseOnSurface, fake("system_neutral1_800"));
        assert_eq!(s.light.inversePrimary, fake("system_accent1_200"));
        assert_eq!(s.dark.inversePrimary, fake("system_accent1_600"));
        assert_eq!(s.light.primaryFixed, fake("system_primary_fixed"));
        assert_eq!(s.dark.onTertiaryFixedVariant, fake("system_on_tertiary_fixed_variant"));
        assert_eq!(s.light.shadow, Color::from_rgb_u8(1, 2, 3));
        assert_eq!(s.dark.scrim, Color::from_rgb_u8(4, 5, 6));
    }

    #[test]
    fn a_missing_role_means_no_system_scheme() {
        let baseline = MaterialSchemes::default();
        assert!(read(&baseline, |n| (n != "system_outline_dark").then(|| fake(n))).is_none());
    }

    #[test]
    fn the_ring_marks_the_accent_that_shows() {
        assert_eq!(accent_ring("4", true), 0);
        assert_eq!(accent_ring("+2", true), 3);
        assert_eq!(accent_ring("system", true), 0);
        assert_eq!(accent_ring("4", false), 4);
        assert_eq!(accent_ring("system", false), 0);
    }

    #[test]
    fn system_puts_every_role_on_the_material_scheme() {
        let baseline = MaterialSchemes::default();
        let system = read(&baseline, |n| Some(fake(n))).unwrap();
        assert_eq!(accent_schemes(&baseline, Accent::System, Some(&system)), system);
        // Without a scheme, System keeps the shipped colours.
        assert_eq!(accent_schemes(&baseline, Accent::System, None), baseline);
        assert_eq!(accent_schemes(&baseline, Accent::Fixed(0), Some(&system)), baseline);
    }

    fn c(argb: u32) -> Color {
        Color::from_argb_encoded(argb)
    }

    #[test]
    fn a_seed_gives_materials_tonal_spot_scheme() {
        // Every role from Google's material-color-utilities 0.4.0
        // (TypeScript): SchemeTonalSpot, spec 2025, phone, seed 0xfffa2bec.
        let s = tonal_spot(0xfffa_2bec);
        let (l, d) = (&s.light, &s.dark);
        let light = [
            (l.primary, 0xff7e_5075), (l.surfaceTint, 0xff7e_5075),
            (l.onPrimary, 0xffff_f7f9), (l.primaryContainer, 0xffee_b5e0),
            (l.onPrimaryContainer, 0xff5c_3154), (l.secondary, 0xff6f_5869),
            (l.onSecondary, 0xffff_f7f9), (l.secondaryContainer, 0xfff8_daee),
            (l.onSecondaryContainer, 0xff61_4b5b), (l.tertiary, 0xff68_5781),
            (l.onTertiary, 0xfffe_f7ff), (l.tertiaryContainer, 0xffe3_ceff),
            (l.onTertiaryContainer, 0xff53_436c), (l.error, 0xffa8_364b),
            (l.onError, 0xffff_f7f7), (l.errorContainer, 0xfff9_7386),
            (l.onErrorContainer, 0xff6e_0523), (l.background, 0xffff_f7f9),
            (l.onBackground, 0xff3a_2f36), (l.surface, 0xffff_f7f9),
            (l.onSurface, 0xff3a_2f36), (l.surfaceVariant, 0xffef_dee7),
            (l.onSurfaceVariant, 0xff68_5c63), (l.outline, 0xff84_777f),
            (l.outlineVariant, 0xffbd_aeb7), (l.inverseSurface, 0xff11_0d10),
            (l.inverseOnSurface, 0xffa4_9a9f), (l.inversePrimary, 0xffee_b5e0),
            (l.primaryFixed, 0xffee_b5e0), (l.onPrimaryFixed, 0xff45_1d3f),
            (l.primaryFixedDim, 0xffe0_a8d2), (l.onPrimaryFixedVariant, 0xff66_3a5e),
            (l.secondaryFixed, 0xfff8_daee), (l.onSecondaryFixed, 0xff4d_3948),
            (l.secondaryFixedDim, 0xffe9_ccdf), (l.onSecondaryFixedVariant, 0xff6b_5565),
            (l.tertiaryFixed, 0xffe3_ceff), (l.onTertiaryFixed, 0xff40_3158),
            (l.tertiaryFixedDim, 0xffd5_c1f1), (l.onTertiaryFixedVariant, 0xff5d_4d76),
            (l.surfaceDim, 0xffe6_d6df), (l.surfaceBright, 0xffff_f7f9),
            (l.surfaceContainerLowest, 0xffff_ffff), (l.surfaceContainerLow, 0xfffe_f0f6),
            (l.surfaceContainer, 0xfff9_eaf1), (l.surfaceContainerHigh, 0xfff3_e4ec),
            (l.surfaceContainerHighest, 0xffef_dee7), (l.shadow, 0xff00_0000),
            (l.scrim, 0xff00_0000),
        ];
        let dark = [
            (d.primary, 0xffe7_b9da), (d.surfaceTint, 0xffe7_b9da),
            (d.onPrimary, 0xff57_3550), (d.primaryContainer, 0xff6b_4763),
            (d.onPrimaryContainer, 0xffff_d8f3), (d.secondary, 0xffdb_bed1),
            (d.onSecondary, 0xff4e_3a49), (d.secondaryContainer, 0xff49_3544),
            (d.onSecondaryContainer, 0xffd3_b7ca), (d.tertiary, 0xffef_dfff),
            (d.onTertiary, 0xff5c_4c75), (d.tertiaryContainer, 0xffe3_ceff),
            (d.onTertiaryContainer, 0xff53_436c), (d.error, 0xfff9_7386),
            (d.onError, 0xff49_0013), (d.errorContainer, 0xff87_1c34),
            (d.onErrorContainer, 0xffff_97a3), (d.background, 0xff11_0d10),
            (d.onBackground, 0xfff2_e1ea), (d.surface, 0xff11_0d10),
            (d.onSurface, 0xfff2_e1ea), (d.surfaceVariant, 0xff2c_232a),
            (d.onSurfaceVariant, 0xffb6_a7b0), (d.outline, 0xff7f_727a),
            (d.outlineVariant, 0xff50_454c), (d.inverseSurface, 0xffff_f7f9),
            (d.inverseOnSurface, 0xff5a_5357), (d.inversePrimary, 0xff78_5370),
            (d.primaryFixed, 0xfff9_c9eb), (d.onPrimaryFixed, 0xff4e_2d48),
            (d.primaryFixedDim, 0xffea_bcdd), (d.onPrimaryFixedVariant, 0xff6d_4965),
            (d.secondaryFixed, 0xfff8_daee), (d.onSecondaryFixed, 0xff4d_3948),
            (d.secondaryFixedDim, 0xffe9_ccdf), (d.onSecondaryFixedVariant, 0xff6b_5565),
            (d.tertiaryFixed, 0xffe3_ceff), (d.onTertiaryFixed, 0xff40_3158),
            (d.tertiaryFixedDim, 0xffd5_c1f1), (d.onTertiaryFixedVariant, 0xff5d_4d76),
            (d.surfaceDim, 0xff11_0d10), (d.surfaceBright, 0xff33_2930),
            (d.surfaceContainerLowest, 0xff00_0000), (d.surfaceContainerLow, 0xff18_1216),
            (d.surfaceContainer, 0xff1f_171d), (d.surfaceContainerHigh, 0xff25_1d23),
            (d.surfaceContainerHighest, 0xff2c_232a), (d.shadow, 0xff00_0000),
            (d.scrim, 0xff00_0000),
        ];
        for (i, (got, want)) in light.iter().chain(dark.iter()).enumerate() {
            assert_eq!(*got, c(*want), "role {i}");
        }
    }

    const ROSE_SEED: u32 = 0xff8c_3241;

    #[test]
    fn a_fixed_accent_takes_every_role_from_its_seed() {
        let baseline = MaterialSchemes::default();
        let rose = accent_schemes(&baseline, Accent::Fixed(4), None);
        assert_eq!(rose, tonal_spot(ROSE_SEED));
        assert_ne!(rose.light.surface, baseline.light.surface);
    }

    #[test]
    fn blue_stays_the_shipped_scheme() {
        let mut baseline = MaterialSchemes::default();
        baseline.light.primary = c(0xff44_5e91);
        assert_eq!(accent_schemes(&baseline, Accent::Fixed(0), None), baseline);
    }

    #[test]
    fn a_circle_shows_its_accents_light_primary() {
        let mut baseline = MaterialSchemes::default();
        baseline.light.primary = c(0xff44_5e91);
        assert_eq!(swatch(&baseline, Accent::Fixed(0), None), c(0xff44_5e91));
        assert_eq!(swatch(&baseline, Accent::Fixed(4), None), tonal_spot(ROSE_SEED).light.primary);
    }
}
