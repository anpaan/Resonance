//! Reading an EQ from an Equalizer APO text file that the user chooses (FR-27).
//!
//! The log must not contain the file's name, path or content.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use ::eq::{
    apo::{parse, SkippedLine},
    Filter,
};
use serde::Serialize;
use settings::NAME_MAX_CHARS;
use tauri::WebviewWindow;
use tauri_plugin_dialog::DialogExt;

use crate::eq_setup;

const MAX_BYTES: u64 = 1024 * 1024;
const MAX_FILTERS: usize = 100;

const NOT_READ: &str = "Could not read the file.";
const TOO_LARGE: &str = "This file is larger than 1 MB, so it was not read.";
const NO_EQ: &str = "No EQ was found in this file.";
const TOO_MANY: &str = "This file has more than 100 filters.";

/// What the file has, for the user to check before `eq_import`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Picked {
    /// Suggested from the file name.
    name: String,
    pub preamp_db: Option<f64>,
    pub filters: Vec<Filter>,
    skipped: Vec<Skipped>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Skipped {
    /// Counted from 1.
    line: usize,
    text: String,
    reason: String,
}

impl From<SkippedLine> for Skipped {
    fn from(skipped: SkippedLine) -> Self {
        Self {
            line: skipped.line,
            text: skipped.text,
            reason: skipped.reason.to_string(),
        }
    }
}

/// Lets the user choose a file and reads it. `None` if they cancel.
#[tauri::command]
pub async fn eq_import_pick(window: WebviewWindow) -> Result<Option<Picked>, String> {
    // The dialog has its own thread; this one only waits for it.
    tauri::async_runtime::spawn_blocking(move || pick(&window))
        .await
        .map_err(|_| NOT_READ.to_string())?
}

fn pick(window: &WebviewWindow) -> Result<Option<Picked>, String> {
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Import an EQ")
        .add_filter("Equalizer APO text (*.txt)", &["txt"]);
    // A failed search is already in the log, and the dialog works without it.
    if let Ok(Some(apo)) = eq_setup::find() {
        dialog = dialog.set_directory(apo.dir());
    }
    let Some(file) = dialog.blocking_pick_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|_| NOT_READ.to_string())?;
    read(&path).map(Some)
}

pub fn read(path: &Path) -> Result<Picked, String> {
    let bytes = read_limited(path).map_err(|error| {
        // Errors of the standard library do not contain the path.
        log::error!("the file to import could not be read: {error}");
        NOT_READ.to_string()
    })?;
    let parsed = parse(&decode(&bytes.ok_or(TOO_LARGE)?));
    if parsed.filters.is_empty() && parsed.preamp_db.is_none() {
        return Err(NO_EQ.into());
    }
    if parsed.filters.len() > MAX_FILTERS {
        return Err(TOO_MANY.into());
    }
    Ok(Picked {
        name: name_of(path),
        preamp_db: parsed.preamp_db,
        filters: parsed.filters,
        skipped: parsed.skipped.into_iter().map(Skipped::from).collect(),
    })
}

/// `None` if the file is too large.
fn read_limited(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= MAX_BYTES).then_some(bytes))
}

/// The file name without its ending, short enough for a profile.
fn name_of(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name: String = stem.trim().chars().take(NAME_MAX_CHARS).collect();
    name.trim_end().to_owned()
}

/// UTF-16 with a BOM, UTF-8, or otherwise Windows-1252, which older editors write.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, rest @ ..] => decode_utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => decode_utf16(rest, u16::from_be_bytes),
        // The parser takes care of a UTF-8 BOM.
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().copied().map(from_windows_1252).collect(),
        },
    }
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    // Half a unit at the end is dropped.
    let units = bytes.as_chunks().0.iter().copied().map(unit);
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn from_windows_1252(byte: u8) -> char {
    /// 0x80 to 0x9F. The five bytes without a character stay control characters.
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => HIGH[usize::from(byte) - 0x80],
        // The rest is the same as in Unicode.
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;
    use crate::eq_setup::testing::TempApo;

    /// Reads a file with this name and content.
    fn read_file(test: &str, name: &str, content: impl AsRef<[u8]>) -> Result<Picked, String> {
        let tmp = TempApo::new(test);
        let path = tmp.path().join(name);
        fs::write(&path, content).unwrap();
        read(&path)
    }

    #[test]
    fn the_result_as_json() {
        let text = "Preamp: -6.2 dB\r\nFilter 1: ON PK Fc 100 Hz Gain 3 dB Q 1.5\r\nInclude: x.txt";
        let picked = read_file("import-json", "HD 600 ParametricEQ.txt", text).unwrap();
        assert_eq!(
            serde_json::to_value(picked).unwrap(),
            json!({
                "name": "HD 600 ParametricEQ",
                "preamp_db": -6.2,
                "filters": [{ "enabled": true, "kind": "pk", "fc": 100.0, "gain_db": 3.0, "q": 1.5 }],
                "skipped": [{
                    "line": 3, "text": "Include: x.txt", "reason": "command Include is not supported"
                }],
            })
        );
    }

    #[test]
    fn a_filter_or_a_preamp_is_enough() {
        let filter = "Filter 1: ON PK Fc 100 Hz Gain 3 dB Q 1.5";
        let picked = read_file("import-filter", "a.txt", filter).unwrap();
        assert_eq!((picked.preamp_db, picked.filters.len()), (None, 1));
        let picked = read_file("import-preamp", "a.txt", "Preamp: 0 dB").unwrap();
        assert_eq!((picked.preamp_db, picked.filters.len()), (Some(0.0), 0));
    }

    #[test]
    fn files_without_an_eq_are_rejected() {
        for content in ["", "\u{feff}", "# Preamp: -6 dB\n", "Hello", "Preamp: loud"] {
            assert_eq!(
                read_file("import-none", "a.txt", content),
                Err(NO_EQ.into()),
                "{content:?}"
            );
        }
    }

    #[test]
    fn files_over_the_limit_are_rejected() {
        let mut content = b"Preamp: -6 dB\n".to_vec();
        content.resize(MAX_BYTES as usize, b'\n');
        assert!(read_file("import-largest", "a.txt", &content).is_ok());
        content.push(b'\n');
        assert_eq!(
            read_file("import-too-large", "a.txt", &content),
            Err(TOO_LARGE.into())
        );
    }

    #[test]
    fn up_to_100_filters_are_read() {
        // Lines that cannot be used do not count.
        let mut content = "Filter: ON LS Fc 100 Hz Gain 3 dB\n".to_owned();
        content += &"Filter: ON PK Fc 100 Hz Gain 3 dB Q 1\n".repeat(MAX_FILTERS);
        let picked = read_file("import-100", "a.txt", &content).unwrap();
        assert_eq!((picked.filters.len(), picked.skipped.len()), (100, 1));
        content += "Filter: OFF PK Fc 100 Hz Gain 3 dB Q 1\n";
        assert_eq!(
            read_file("import-101", "a.txt", &content),
            Err("This file has more than 100 filters.".into())
        );
    }

    #[test]
    fn a_missing_file_is_an_error() {
        assert_eq!(read(Path::new(r"Z:\no\such.txt")), Err(NOT_READ.into()));
    }

    #[test]
    fn decodes_all_encodings() {
        let text = "# Tai nghe Ân 🎧\nPreamp: -6 dB";
        let utf16 = |bytes: fn(u16) -> [u8; 2]| -> Vec<u8> {
            "\u{feff}"
                .encode_utf16()
                .chain(text.encode_utf16())
                .flat_map(bytes)
                .collect()
        };
        assert_eq!(decode(text.as_bytes()), text);
        assert_eq!(decode(&utf16(u16::to_le_bytes)), text);
        assert_eq!(decode(&utf16(u16::to_be_bytes)), text);
        assert_eq!(decode(b"\x80 \x93caf\xe9\x94 \x9f"), "€ “café” Ÿ");
        // Half a character at the end.
        assert_eq!(decode(b"\xff\xfea\0b"), "a");
    }

    #[test]
    fn encoded_files_give_the_same_eq() {
        // With a no-break space, which is the byte 0xA0 in Windows-1252.
        let text = "Filter 1: ON PK Fc 1\u{a0}250 Hz Gain 3 dB Q 1";
        let mut utf16 = vec![0xff, 0xfe];
        utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let windows_1252: Vec<u8> = text.chars().map(|c| c as u8).collect();
        let utf8_bom = format!("\u{feff}{text}").into_bytes();
        for content in [text.into(), utf8_bom, utf16, windows_1252] {
            let picked = read_file("import-encodings", "a.txt", content).unwrap();
            assert_eq!(picked.filters[0].fc, 1250.0);
            assert_eq!(picked.skipped, []);
        }
    }

    #[test]
    fn the_name_comes_from_the_file() {
        let long = format!(r"C:\a\{} b.txt", "é".repeat(59));
        for (path, name) in [
            (r"C:\a\peace.txt", "peace"),
            (r"C:\a\Tai nghe Ân v1.2.txt", "Tai nghe Ân v1.2"),
            (r"C:\a\ spaces .txt", "spaces"),
            // Characters, not bytes, and no space at the cut.
            (long.as_str(), &"é".repeat(59)),
        ] {
            assert_eq!(name_of(Path::new(path)), name);
        }
        let long = format!("{}.txt", "x".repeat(100));
        assert_eq!(name_of(Path::new(&long)).chars().count(), NAME_MAX_CHARS);
    }
}
