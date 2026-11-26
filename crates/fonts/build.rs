//! Optional craft-fonts build input (https://github.com/storytold/craft-fonts, recipe from its
//! `docs/integration.md`). With `CRAFT_FONTS_DIR=<checkout>` the fonts in its
//! `fonts/manifest.txt` are embedded as `CRAFT_FONTS`; unset, `CRAFT_FONTS` is empty. Web
//! (wasm32) builds embed the small Arabic/Georgian interface faces and BIZ UDPGothic Regular
//! (about 5 MB) for the CJK interface, and drop the other CJK faces to stay within the web size
//! budget. With `CRAFT_FONTS_REQUIRED` (releases), a native
//! build also fails when the checkout has no font for a CJK interface language (Japanese,
//! Simplified Chinese), as an outdated pin once did (#241). It only reads the local checkout: no
//! network.
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=CRAFT_FONTS_DIR");
    println!("cargo::rerun-if-env-changed=CRAFT_FONTS_REQUIRED");
    let mut src = String::from("pub static CRAFT_FONTS: &[CraftFont] = &[\n");
    if let Some(dir) = std::env::var_os("CRAFT_FONTS_DIR").map(PathBuf::from) {
        match craft_fonts(&dir) {
            Ok((entries, covered)) => {
                src.push_str(&entries);
                // Each CJK interface language needs its own face: without the Chinese one, Chinese
                // menus fall back to the Japanese face and show boxes for simplified hanzi (#241).
                let wasm = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "wasm32");
                if std::env::var_os("CRAFT_FONTS_REQUIRED").is_some() && !wasm {
                    for s in REQUIRED_SCRIPTS.iter().filter(|s| !covered.iter().any(|c| c == *s)) {
                        println!("cargo::error=CRAFT_FONTS_DIR={}: no {s} font in fonts/manifest.txt (craft-fonts too old?)", dir.display());
                    }
                }
            }
            Err(e) if std::env::var_os("CRAFT_FONTS_REQUIRED").is_some() => {
                println!("cargo::error=CRAFT_FONTS_DIR={}: {e}", dir.display());
            }
            Err(e) => println!("cargo::warning=building without craft-fonts: CRAFT_FONTS_DIR={}: {e}", dir.display()),
        }
    }
    src.push_str(&ui_subsets());
    src.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("craft_fonts.rs");
    if let Err(e) = std::fs::write(&out, src) {
        println!("cargo::error=writing {}: {e}", out.display());
    }
}

/// The web build's derived interface faces: the family name `packaging/acowork/subset-ui-font.py`
/// writes into the file, the environment variable that points at it, and the ISO 15924 scripts
/// `crates/fonts/src/lib.rs` selects it by.
const UI_SUBSETS: &[(&str, &str, &[&str])] =
    &[("WordCraft UI Hans", "WORDCRAFT_UI_HANS_SUBSET", &["Hans", "Hant"]), ("WordCraft UI Kore", "WORDCRAFT_UI_KORE_SUBSET", &["Kore"])];

/// More `CraftFont` lines, for the interface faces a web build was handed as subsets.
///
/// The web build drops the 13 MB LXGW face that native builds use for Chinese (see
/// [`craft_fonts`]), which leaves Chinese menus showing boxes for every simplified hanzi the
/// Japanese face lacks — a quarter of this interface's own catalog (#241) — and it never had a
/// Korean face at all. A hosted build has no system fonts to fall back on either, so
/// `packaging/acowork/subset-ui-font.py` cuts those faces down to the characters the embedded
/// catalogs actually render (~0.8 MB for both) and this adds them back. Unset, nothing changes:
/// the table stays exactly what the manifest says.
fn ui_subsets() -> String {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        // Native builds embed the full faces from the manifest; a subset would only add weight.
        for (_, var, _) in UI_SUBSETS {
            println!("cargo::rerun-if-env-changed={var}");
            if std::env::var_os(var).is_some_and(|p| !p.is_empty()) {
                println!("cargo::warning={var} is set for a native build, which already embeds the full faces; ignoring");
            }
        }
        return String::new();
    }
    let mut out = String::new();
    for (family, var, scripts) in UI_SUBSETS {
        println!("cargo::rerun-if-env-changed={var}");
        let Some(path) = std::env::var_os(var).filter(|p| !p.is_empty()) else {
            continue;
        };
        let path = PathBuf::from(path);
        let scripts: Vec<String> = scripts.iter().map(|s| format!("{s:?}")).collect();
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > 4096 => {
                println!("cargo::rerun-if-changed={}", path.display());
                let _ = writeln!(
                    out,
                    "    CraftFont {{ family: {family:?}, style: \"Regular\", scripts: &[{}], bytes: include_bytes!({:?}) }},",
                    scripts.join(", "),
                    path.display().to_string(),
                );
            }
            Ok(_) => println!("cargo::error={var}={}: too small to be an interface face", path.display()),
            Err(e) => println!("cargo::error={var}={}: {e}", path.display()),
        }
    }
    out.push_str("\n");
    out
}

/// Scripts a release build (`CRAFT_FONTS_REQUIRED`, native) must embed a font for: the CJK
/// interface languages' (Japanese, Simplified Chinese).
const REQUIRED_SCRIPTS: &[&str] = &["Jpan", "Hans"];

/// One `CraftFont { .. }` initialiser per manifest line, and the scripts the embedded fonts cover.
fn craft_fonts(dir: &std::path::Path) -> Result<(String, Vec<String>), String> {
    let manifest = dir.join("fonts/manifest.txt");
    println!("cargo::rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let wasm = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "wasm32");
    let mut out = String::new();
    let mut covered = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = line.split(" | ").map(str::trim).collect();
        let [family, style, file, scripts, ..] = f.as_slice() else {
            return Err(format!("malformed manifest line: {line}"));
        };
        // The web build keeps the small Arabic/Georgian interface faces plus the one CJK
        // interface face: a browser has no system fonts, so without it a Chinese or Japanese
        // interface draws boxes. BIZ UDPGothic Regular is the smallest face that covers the CJK
        // interface catalogs (~5 MB); the rest of the CJK families stay native-only.
        let small_ui_face = scripts.split(',').any(|s| matches!(s.trim(), "Arab" | "Geor"));
        let cjk_ui_face = *family == "BIZ UDPGothic" && *style == "Regular";
        if wasm && !small_ui_face && !cjk_ui_face {
            continue;
        }
        let path = dir.join(file).canonicalize().map_err(|e| format!("{file}: {e}"))?;
        println!("cargo::rerun-if-changed={}", path.display());
        covered.extend(scripts.split(',').map(|s| s.trim().to_string()));
        let scripts: Vec<String> = scripts.split(',').map(|s| format!("{:?}", s.trim())).collect();
        let _ = writeln!(
            out,
            "    CraftFont {{ family: {family:?}, style: {style:?}, scripts: &[{}], bytes: include_bytes!({:?}) }},",
            scripts.join(", "),
            path.display().to_string(),
        );
    }
    Ok((out, covered))
}
