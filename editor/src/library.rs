//! The prop library: the models shipped with the editor (all tried in the
//! game) plus the user's own list, and the parser for "Import names…".

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CATEGORIES: [&str; 8] = ["workshop", "furniture", "seating", "bed", "kitchen", "lighting", "outdoor", "other"];

/// The library shipped with the editor, built into the program.
pub const BUILTIN_JSON: &str = include_str!("../data/props.json");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibProp {
    pub model: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default = "default_size")]
    pub size: [f64; 2],
    /// How high it is, where the user said so; else the category's height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    #[serde(default)]
    pub tried: bool,
}

fn default_category() -> String {
    "other".into()
}

fn default_size() -> [f64; 2] {
    [0.8, 0.8]
}

/// A drawing size (metres, approximate) for a category.
pub fn size_for_category(cat: &str) -> [f64; 2] {
    match cat {
        "bed" => [1.6, 2.0],
        "kitchen" => [0.8, 0.7],
        "seating" => [0.8, 0.8],
        "furniture" => [1.0, 0.6],
        "lighting" => [0.4, 0.4],
        "workshop" => [1.0, 0.6],
        "outdoor" => [1.0, 1.0],
        _ => [0.8, 0.8],
    }
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub builtin: Vec<LibProp>,
    pub user: Vec<LibProp>,
}

impl Library {
    pub fn load(user_file: Option<&Path>) -> (Self, Option<String>) {
        let builtin: Vec<LibProp> = serde_json::from_str(BUILTIN_JSON).unwrap_or_default();
        let mut err = None;
        let user = match user_file {
            Some(p) if p.exists() => {
                match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Vec<LibProp>>(&t).map_err(|e| e.to_string())) {
                    Ok(v) => v,
                    Err(e) => {
                        err = Some(format!("Could not read {}: {e}", p.display()));
                        Vec::new()
                    }
                }
            }
            _ => Vec::new(),
        };
        (Library { builtin, user }, err)
    }

    pub fn save_user(&self, user_file: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.user).map_err(|e| e.to_string())? + "\n";
        crate::model::write_atomic(user_file, &text).map_err(|e| e.to_string())
    }

    /// Looks a model up, the shipped library first.
    pub fn find(&self, model: &str) -> Option<&LibProp> {
        self.builtin.iter().chain(self.user.iter()).find(|p| p.model.eq_ignore_ascii_case(model))
    }

    pub fn all(&self) -> impl Iterator<Item = (&LibProp, bool)> {
        self.builtin.iter().map(|p| (p, false)).chain(self.user.iter().map(|p| (p, true)))
    }

    /// Keeps the size the user gave for a model of theirs that nobody could
    /// measure. `true`: it is another one than before.
    pub fn set_size(&mut self, model: &str, [w, d, h]: [f64; 3]) -> bool {
        let sound = [w, d, h].iter().all(|x| x.is_finite() && *x > 0.0);
        let Some(p) = self.user.iter_mut().find(|p| sound && p.model.eq_ignore_ascii_case(model)) else { return false };
        let new = p.size != [w, d] || p.high != Some(h);
        (p.size, p.high) = ([w, d], Some(h));
        new
    }

    pub fn contains(&self, model: &str) -> bool {
        self.find(model).is_some()
    }

    /// Adds the props of an imported text that are not in the library yet.
    /// Returns how many were added and how many lines were skipped.
    pub fn import_text(&mut self, text: &str) -> (usize, usize) {
        let mut added = 0;
        let mut skipped = 0;
        for line in text.lines() {
            match parse_import_line(line) {
                Some((name, desc)) => {
                    if self.contains(&name) {
                        skipped += 1;
                        continue;
                    }
                    self.user.push(imported_prop(&name, &desc));
                    added += 1;
                }
                None => {
                    if !line.trim().is_empty() && !is_comment(line) {
                        skipped += 1;
                    }
                }
            }
        }
        (added, skipped)
    }
}

/// A valid model name: letters, digits, `_`, `-` and `.`.
pub fn model_name_is_valid(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('#') || t.starts_with("//") || t.starts_with(';')
}

/// Parses one line of an import file: `name` or `name | what it is | anything`.
/// Returns the model name and the description (may be empty); `None` for
/// blank lines, comments and lines without a valid model name.
pub fn parse_import_line(line: &str) -> Option<(String, String)> {
    if line.trim().is_empty() || is_comment(line) {
        return None;
    }
    let mut parts = line.split('|');
    let name = parts.next()?.trim().trim_matches(|c| c == '"' || c == '\'' || c == ',').trim();
    if !model_name_is_valid(name) {
        return None;
    }
    let desc = parts.next().map(|s| s.trim().to_string()).unwrap_or_default();
    Some((name.to_string(), desc))
}

/// Keywords per category, checked in this order. A word of the name or
/// description matches when it starts with the keyword.
const KEYWORDS: [(&str, &[&str]); 7] = [
    ("bed", &["bed", "mattress", "bunk"]),
    ("kitchen", &["fridge", "cooker", "stove", "oven", "sink", "kitchen", "microwave", "kettle", "dishwasher", "toaster", "freezer"]),
    ("workshop", &["tool", "tyre", "tire", "workbench", "worklight", "jack", "hoist", "compressor", "wrench", "welder", "vice", "anvil"]),
    ("lighting", &["lamp", "light", "chandelier", "lantern", "candle"]),
    ("seating", &["sofa", "couch", "chair", "stool", "bench", "lounger", "seat", "armchair", "settee"]),
    ("furniture", &["table", "desk", "shelf", "shelves", "cabinet", "wardrobe", "dresser", "drawer", "cupboard", "bookcase", "rug", "tv"]),
    ("outdoor", &["parasol", "umbrella", "cone", "barrel", "fence", "plant", "bbq", "grill", "pool", "hedge"]),
];

/// Guesses a category from a model name and its description.
pub fn guess_category(name: &str, desc: &str) -> &'static str {
    let text = format!("{name} {desc}").to_ascii_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).collect();
    for (cat, kws) in KEYWORDS.iter() {
        if words.iter().any(|w| kws.iter().any(|k| w.starts_with(k))) {
            return cat;
        }
    }
    "other"
}

/// Whether it is a lamp, as far as its category or its name says.
pub fn is_lamp(lib: &Library, model: &str) -> bool {
    lib.find(model).is_some_and(|p| p.category == "lighting")
        || model
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|w| ["light", "lamp", "worklight", "lantern", "chandelier", "candle"].contains(&w))
}

/// A library entry for an imported name: not tried in the game yet.
pub fn imported_prop(name: &str, desc: &str) -> LibProp {
    let category = guess_category(name, desc).to_string();
    LibProp {
        model: name.to_string(),
        label: if desc.is_empty() { name.to_string() } else { desc.to_string() },
        size: size_for_category(&category),
        high: None,
        category,
        tried: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_library_is_the_18_tried_models() {
        let (lib, err) = Library::load(None);
        assert!(err.is_none());
        assert_eq!(lib.builtin.len(), 18);
        assert!(lib.builtin.iter().all(|p| p.tried && p.model.starts_with("prop_am_")));
        assert!(lib.builtin.iter().all(|p| CATEGORIES.contains(&p.category.as_str())));
        assert!(lib.builtin.iter().all(|p| p.size[0] > 0.0 && p.size[1] > 0.0));
        assert!(lib.contains("prop_am_sofa_01a_3s"));
        assert!(lib.contains("PROP_AM_SOFA_01A_3S"));
        assert!(!lib.contains("prop_nothing"));
    }

    #[test]
    fn import_line_parser() {
        assert_eq!(parse_import_line("prop_bed_01"), Some(("prop_bed_01".into(), "".into())));
        assert_eq!(parse_import_line("  prop_fridge_01 | a tall fridge | seen in the hotel "), Some(("prop_fridge_01".into(), "a tall fridge".into())));
        assert_eq!(parse_import_line(""), None);
        assert_eq!(parse_import_line("   "), None);
        assert_eq!(parse_import_line("# a comment"), None);
        assert_eq!(parse_import_line("// another"), None);
        assert_eq!(parse_import_line("not a name | x"), None);
        assert_eq!(parse_import_line("\"prop_x\","), Some(("prop_x".into(), "".into())));
    }

    #[test]
    fn category_guesses() {
        assert_eq!(guess_category("v_res_d_bed", ""), "bed");
        assert_eq!(guess_category("prop_x_01", "double bed"), "bed");
        assert_eq!(guess_category("v_res_fridgemodsml", ""), "kitchen");
        assert_eq!(guess_category("prop_cooker_03", ""), "kitchen");
        assert_eq!(guess_category("prop_kitchen_sink_01", ""), "kitchen");
        assert_eq!(guess_category("prop_ld_farm_couch01", ""), "seating");
        assert_eq!(guess_category("prop_bar_stool_01", ""), "seating"); // not "tool"
        assert_eq!(guess_category("prop_toolchest_01", ""), "workshop");
        assert_eq!(guess_category("prop_wheel_tyre", ""), "workshop");
        assert_eq!(guess_category("prop_floor_lamp_02", ""), "lighting");
        let (lib, _) = Library::load(None);
        assert!(is_lamp(&lib, "prop_am_light_floor_lamp_01a") && is_lamp(&lib, "prop_am_worklight_01a") && is_lamp(&lib, "some_lamp_02"));
        assert!(!is_lamp(&lib, "prop_am_workbench_metal_01a") && !is_lamp(&lib, "prop_lightning_rod"));
        assert_eq!(guess_category("prop_table_03", ""), "furniture");
        assert_eq!(guess_category("prop_beach_parasol_01", ""), "outdoor");
        assert_eq!(guess_category("prop_thing_01", "something odd"), "other");
    }

    #[test]
    fn import_adds_untried_and_skips_known() {
        let (mut lib, _) = Library::load(None);
        let text = "prop_bed_01 | bed\nprop_am_sofa_01a_3s\n\n# note\nbad name here\nprop_cooker_03 | cooker\nprop_bed_01\n";
        let (added, skipped) = lib.import_text(text);
        assert_eq!(added, 2);
        assert_eq!(skipped, 3); // known sofa, bad line, repeated bed
        let bed = lib.find("prop_bed_01").unwrap();
        assert!(!bed.tried);
        assert_eq!(bed.category, "bed");
        assert_eq!(bed.label, "bed");
        assert_eq!(lib.find("prop_cooker_03").unwrap().category, "kitchen");
    }

    #[test]
    fn a_size_the_user_gave_is_kept() {
        let mut lib = Library { builtin: Vec::new(), user: vec![imported_prop("some_wall", "a wall")] };
        assert!(!lib.set_size("another", [1.0, 0.2, 2.8]) && !lib.set_size("some_wall", [1.0, f64::NAN, 2.8]));
        assert!(lib.set_size("SOME_WALL", [1.0, 0.2, 2.8]) && !lib.set_size("some_wall", [1.0, 0.2, 2.8]));
        let shape = crate::scene3d::prop_shape(&lib, &crate::propmodels::PropModels::default(), "some_wall");
        assert_eq!(shape.size, [1.0, 0.2, 2.8]);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("library.json");
        lib.save_user(&file).unwrap();
        assert_eq!(Library::load(Some(&file)).0.user, lib.user);
        // A library from before has no heights.
        std::fs::write(&file, r#"[{"model":"old","size":[1,2]}]"#).unwrap();
        assert_eq!(Library::load(Some(&file)).0.user[0].high, None);
    }

    #[test]
    fn user_library_file_round_trip() {
        let dir = std::env::temp_dir().join(format!("vodkaedit-lib-{}", std::process::id()));
        let file = dir.join("props-user.json");
        let (mut lib, _) = Library::load(Some(&file));
        assert!(lib.user.is_empty());
        lib.user.push(imported_prop("prop_bed_01", "Bed"));
        lib.save_user(&file).unwrap();
        let (again, err) = Library::load(Some(&file));
        assert!(err.is_none());
        assert_eq!(again.user, lib.user);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
