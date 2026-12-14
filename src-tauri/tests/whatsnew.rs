//! A release cannot ship without notes: the running version needs an entry in ui/whatsnew.js,
//! and every line of it needs a Spanish translation in ui/i18n.js.
use std::fs::read_to_string;

fn ui(file: &str) -> String {
    read_to_string(format!("{}/../ui/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn current_version_has_translated_notes() {
    let (notes, i18n) = (ui("whatsnew.js"), ui("i18n.js"));
    let head = format!("'{}': [", env!("CARGO_PKG_VERSION"));
    let (_, rest) = notes.split_once(&head).unwrap_or_else(|| panic!("ui/whatsnew.js has no entry {head}"));
    let lines: Vec<&str> = rest.lines().skip(1).take_while(|l| !l.trim_start().starts_with(']')).collect();
    assert!(!lines.is_empty(), "entry {head} is empty");
    for l in lines {
        let text = l.trim().trim_end_matches(',');
        assert!(i18n.contains(&format!("{text}: '")), "no Spanish line for {text} in ui/i18n.js");
    }
}
