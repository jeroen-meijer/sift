use std::{env, fs, path::PathBuf};

const TOKENS: &str = "../src/styles/tokens.css";
const THEMES: &[(&str, Option<&str>)] = &[
    ("cobalt", None),
    ("cobalt-oled", Some("cobalt")),
    ("nocturne", None),
    ("ink", None),
    ("graphite", None),
    ("snow", None),
];
const PALETTE: &[(&str, &str)] = &[
    ("RESULTS", "results"),
    ("TITLE", "titlebar"),
    ("SIDE", "sidebar"),
    ("TOOLBAR", "toolbar"),
    ("PREVIEW", "preview"),
    ("RAISED", "raised"),
    ("WELL", "wave-surface"),
    ("FIELD", "field"),
    ("CONTROL", "control"),
    ("HOVER", "hover"),
    ("SELECTED", "row-selected"),
    ("DIVIDER", "divider"),
    ("HAIRLINE", "hairline"),
    ("TEXT", "text"),
    ("SELECTED_TEXT", "text-selected"),
    ("FOCUS", "focus"),
    ("SECONDARY", "text-secondary"),
    ("MUTED", "text-muted"),
    ("DIM", "text-faint"),
    ("DANGER", "danger-text"),
    ("GHOST", "text-ghost"),
    ("ACCENT", "accent-highlight"),
    ("ACCENT_BUTTON", "accent-button"),
    ("ON_ACCENT_BUTTON", "on-accent-button"),
    ("ACTIVE", "accent-fill"),
    ("PRESSED", "accent-selected"),
    ("TAG_DRUMS", "tag-drums-dot"),
    ("TAG_SYNTHS", "tag-synths-dot"),
    ("TAG_FX", "tag-fx-dot"),
    ("TAG_FIELD", "tag-field-dot"),
    ("TAG_AMBIENCE", "tag-ambience-dot"),
    ("TAG_VOCALS", "tag-vocals-dot"),
    ("TAG_GENRE", "tag-genre-dot"),
    ("TAG_FALLBACK", "tag-fallback-dot"),
    ("TAG_GROUND", "tag-mix-ground"),
    ("WAVE_INK", "wave-ink"),
    ("WAVE_BASS", "wave-bass"),
    ("WAVE_LOW_MID", "wave-low-mid"),
    ("WAVE_HIGH_MID", "wave-high-mid"),
    ("WAVE_TREBLE", "wave-treble"),
    ("WAVE_GRID", "wave-grid"),
    ("WAVE_GRID_BAR", "wave-grid-bar"),
];

fn main() {
    println!("cargo:rerun-if-changed={TOKENS}");
    let css = fs::read_to_string(TOKENS).expect("read Sift theme tokens");
    let mut constants = String::from("pub struct Palette {\n");
    for (name, _) in PALETTE {
        constants.push_str(&format!("pub {}: Color32,\n", name.to_ascii_lowercase()));
    }
    constants.push_str("}\n");
    for &(theme, base) in THEMES {
        let block = theme_block(&css, theme);
        let base = base.map(|base| theme_block(&css, base));
        constants.push_str(&format!(
            "static {}: Palette = Palette {{\n",
            theme.to_ascii_uppercase().replace('-', "_")
        ));
        for (name, role) in PALETTE {
            let property = format!("--color-{role}:");
            let value = block
                .lines()
                .chain(base.into_iter().flat_map(str::lines))
                .find_map(|line| line.trim().strip_prefix(&property))
                .and_then(|value| value.trim().strip_suffix(';'))
                .unwrap_or_else(|| panic!("Missing color {role} for {theme}"));
            let [r, g, b, a] = css_color(value)
                .unwrap_or_else(|| panic!("Invalid color {value} for {theme}.{role}"));
            constants.push_str(&format!(
                "{}: Color32::from_rgba_unmultiplied_const({r}, {g}, {b}, {a}),\n",
                name.to_ascii_lowercase()
            ));
        }
        constants.push_str("};\n");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(out.join("palettes.rs"), constants).expect("write native palettes");
}

fn theme_block<'a>(css: &'a str, theme: &str) -> &'a str {
    let (_, declarations) = css
        .split_once(&format!("[data-theme=\"{theme}\"] {{"))
        .unwrap_or_else(|| panic!("Missing theme {theme}"));
    declarations.split_once('}').expect("Theme block end").0
}

fn css_color(value: &str) -> Option<[u8; 4]> {
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() == 6 {
            let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
            return Some([r, g, b, u8::MAX]);
        }
        return None;
    }
    let args = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let (rgb, alpha) = args.split_once('/')?;
    let values = rgb
        .split_whitespace()
        .map(str::parse::<u8>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [r, g, b] = values.as_slice() else {
        return None;
    };
    let percent = alpha.trim().strip_suffix('%')?.parse::<f32>().ok()?;
    Some([*r, *g, *b, (percent * 2.55).round() as u8])
}
