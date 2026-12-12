//! Parser for official Telegram Desktop `.tdesktop-theme` palette files (`key: #rrggbb;`).

use std::collections::HashMap;

use crate::Rgba;

/// Parse a `.tdesktop-theme` palette text (e.g. `windowBg: #17212b;`).
pub fn parse_tdesktop_palette(content: &str) -> HashMap<String, Rgba> {
    let mut vars: HashMap<String, Rgba> = HashMap::new();
    let mut raw_refs: Vec<(String, String)> = Vec::new();

    for line in content.lines() {
        let stripped = line.split("//").next().unwrap_or("").trim();
        if stripped.is_empty() {
            continue;
        }
        let Some((k, v)) = stripped.split_once(':') else {
            continue;
        };
        let key = k.trim().to_string();
        let val = v.trim().trim_end_matches(';').trim().to_string();
        if let Some(rgba) = Rgba::from_hex(&val) {
            vars.insert(key, rgba);
        } else {
            raw_refs.push((key, val));
        }
    }

    // Resolve variable aliases (e.g. `dialogsBg: windowBg;`)
    for _ in 0..4 {
        for (key, alias) in &raw_refs {
            if let Some(color) = vars.get(alias).copied() {
                vars.insert(key.clone(), color);
            }
        }
    }

    vars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tdesktop_theme() {
        let sample = r#"
            // Telegram Night snippet
            windowBg: #17212b;
            dialogsBg: windowBg;
            msgOutBg: #2b5278;
        "#;
        let map = parse_tdesktop_palette(sample);
        assert_eq!(map.get("windowBg"), Rgba::from_hex("#17212b").as_ref());
        assert_eq!(map.get("dialogsBg"), Rgba::from_hex("#17212b").as_ref());
        assert_eq!(map.get("msgOutBg"), Rgba::from_hex("#2b5278").as_ref());
    }
}
