//! Reading `INDEX.md`.

use serde::Serialize;

pub(crate) const RAW_BASE: &str =
    "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results";

/// One measurement of a headphone. The same headphone can have several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub name: String,
    /// Who measured it, such as "oratory1990".
    pub source: String,
    /// What it was measured on, such as "GRAS 43AG-7".
    pub rig: Option<String>,
    /// Unique. Relative to `results/` and percent-encoded, as in the index.
    pub path: String,
}

impl Entry {
    /// `<path>/<last path segment> ParametricEQ.txt`. The segment is already encoded.
    pub(crate) fn parametric_url(&self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or(&self.path);
        format!("{RAW_BASE}/{}/{file}%20ParametricEQ.txt", self.path)
    }
}

/// Returns the entries and the number of list lines that cannot be read.
pub(crate) fn parse(text: &str) -> (Vec<Entry>, usize) {
    let mut entries = Vec::new();
    let mut unreadable = 0;
    for line in text.lines().filter(|l| l.starts_with('-')) {
        match parse_line(line) {
            Some(entry) => entries.push(entry),
            None => unreadable += 1,
        }
    }
    (entries, unreadable)
}

/// Parses `- [Name](./source/rig/Name%20encoded) by Source on Rig` ("on Rig" optional).
fn parse_line(line: &str) -> Option<Entry> {
    let rest = line.trim_end().strip_prefix("- [")?;
    let (name, rest) = rest.split_once("](./")?;
    // The path can hold parentheses but never a space, so the first ") by " closes the link.
    let (path, by) = rest.split_once(") by ")?;
    let (source, rig) = match by.split_once(" on ") {
        Some((source, rig)) => (source, Some(rig.to_owned())),
        None => (by, None),
    };
    if name.is_empty() || path.is_empty() || path.contains(' ') || source.is_empty() {
        return None;
    }
    Some(Entry {
        name: name.to_owned(),
        source: source.to_owned(),
        rig,
        path: path.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_source_and_rig() {
        let entry = parse_line(
            "- [1Custom SA02](./crinacle/711%20in-ear/1Custom%20SA02) by crinacle on 711",
        );
        assert_eq!(
            entry,
            Some(Entry {
                name: "1Custom SA02".into(),
                source: "crinacle".into(),
                rig: Some("711".into()),
                path: "crinacle/711%20in-ear/1Custom%20SA02".into(),
            })
        );
    }

    #[test]
    fn the_rig_can_be_missing() {
        let line =
            "- [Sennheiser HD 600](./oratory1990/over-ear/Sennheiser%20HD%20600) by oratory1990";
        let entry = parse_line(line).unwrap();
        assert_eq!(entry.source, "oratory1990");
        assert_eq!(entry.rig, None);
        assert_eq!(
            entry.parametric_url(),
            "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results/oratory1990/\
             over-ear/Sennheiser%20HD%20600/Sennheiser%20HD%20600%20ParametricEQ.txt"
        );
    }

    #[test]
    fn keeps_parentheses_in_name_and_path() {
        let entry = parse_line(
            "- [1MORE Aero (ANC Off)](./HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)) by HypetheSonics on GRAS RA0045",
        )
        .unwrap();
        assert_eq!(entry.name, "1MORE Aero (ANC Off)");
        assert_eq!(
            entry.path,
            "HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)"
        );
        assert_eq!(entry.rig.as_deref(), Some("GRAS RA0045"));
        assert!(entry.parametric_url().ends_with(
            "/1MORE%20Aero%20(ANC%20Off)/1MORE%20Aero%20(ANC%20Off)%20ParametricEQ.txt"
        ));
    }

    #[test]
    fn counts_unreadable_lines() {
        let text = "# Index\r\ntext\r\n\r\n- broken\r\n- [](./s/A) by S\r\n- [A](./s/A B) by S\r\n\
                    - [A](./s/A)\r\n- [A](./s/A) by S\r\n";
        let (entries, unreadable) = parse(text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source, "S");
        assert_eq!(unreadable, 4);
    }
}
