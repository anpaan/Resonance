//! Writing an EQ profile to an Equalizer APO text file that the user chooses (FR-27).
//!
//! The log must not contain the file's name or path, or the profile's name.

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    process, thread,
    time::Duration,
};

use ::eq::EqProfile;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::{eq_profiles, eq_setup};

const RENAME_TRIES: u32 = 10;
const RENAME_PAUSE: Duration = Duration::from_millis(30);

const NOT_WRITTEN: &str = "Could not write the file. Nothing was changed.";
const DENIED: &str = "Windows did not allow writing the file. Nothing was changed.";
const APO_FOLDER: &str =
    "Choose another folder. Files in Equalizer APO's own folder can change your sound.";

/// Lets the user choose a file and writes the profile to it. `false` if they cancel.
///
/// Takes a whole profile, so that it also works for one that is not saved yet.
#[tauri::command]
pub async fn eq_export(window: WebviewWindow, profile: EqProfile) -> Result<bool, String> {
    // The dialog has its own thread; this one only waits for it.
    tauri::async_runtime::spawn_blocking(move || export(&window, &profile))
        .await
        .map_err(|_| NOT_WRITTEN.to_string())?
}

fn export(window: &WebviewWindow, profile: &EqProfile) -> Result<bool, String> {
    let text = text_of(profile)?;
    // Without knowing APO's folder the choice could not be checked, so this comes first.
    let apo = eq_setup::find()?;
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Export the EQ")
        .add_filter("Equalizer APO text (*.txt)", &["txt"])
        .set_file_name(file_name(&profile.name));
    // Without it, Windows chooses a folder.
    if let Ok(documents) = window.path().document_dir() {
        dialog = dialog.set_directory(documents);
    }
    let Some(file) = dialog.blocking_save_file() else {
        return Ok(false);
    };
    let path = file.into_path().map_err(|_| NOT_WRITTEN.to_string())?;
    save(&path, &text, apo.as_ref().map(|apo| apo.dir()))?;
    Ok(true)
}

/// What `active.txt` would get, with the line ends that Windows editors expect.
pub fn text_of(profile: &EqProfile) -> Result<String, String> {
    eq_profiles::check(profile)
        .and_then(|()| ::eq::apo::write(profile))
        .map(|text| text.replace('\n', "\r\n"))
        .map_err(|error| format!("The EQ was not exported: the {error}."))
}

/// The profile's name as a file name that Windows allows.
fn file_name(name: &str) -> String {
    let allowed = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
    let name: String = name
        .chars()
        .map(|c| if allowed(c) { c } else { '_' })
        .collect();
    match name.trim_end_matches(['.', ' ']) {
        "" => "EQ.txt".into(),
        name if is_reserved(name) => format!("_{name}.txt"),
        name => format!("{name}.txt"),
    }
}

/// Windows takes these for devices, also with an ending: `NUL.old.txt`.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end().to_uppercase();
    let numbered = |port| {
        stem.strip_prefix(port).is_some_and(|number| {
            let mut chars = number.chars();
            // Windows counts the superscript digits too.
            matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
    };
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || numbered("COM")
        || numbered("LPT")
}

fn save(path: &Path, text: &str, apo: Option<&Path>) -> Result<(), String> {
    let target = check_folder(path, apo).map_err(|error| failed(&error))?;
    let target = target.ok_or(APO_FOLDER)?;
    replace(&target, text.as_bytes()).map_err(|error| failed(&error))
}

fn failed(error: &io::Error) -> String {
    // Errors of the standard library do not contain the path.
    log::error!("the EQ could not be exported: {error}");
    match error.kind() {
        io::ErrorKind::PermissionDenied => DENIED.into(),
        _ => NOT_WRITTEN.into(),
    }
}

/// The real path of the file, or `None` if it is in APO's folder.
fn check_folder(path: &Path, apo: Option<&Path>) -> io::Result<Option<PathBuf>> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let folder = folder.canonicalize()?;
    let target = match path.canonicalize() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => folder.join(name),
        result => result?,
    };
    if let Some(apo) = apo {
        let apo = apo.canonicalize()?;
        // An existing file can be a link, so its own folder and the one it leads to both count.
        if is_inside(&folder, &apo) || is_inside(&target, &apo) {
            return Ok(None);
        }
    }
    Ok(Some(target))
}

/// Both must be real paths. Windows does not distinguish upper and lower case.
fn is_inside(path: &Path, folder: &Path) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(folder))
}

/// Writes a new file next to `target` and renames it, so that a failure leaves `target` as it was.
fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = target.with_file_name(format!("resonance-export-{}.tmp", process::id()));
    // Never an existing file: the folder is the user's.
    let mut file = File::create_new(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| rename(&temp, target));
    if result.is_err() {
        // The first error is the one that matters.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Tries again for a moment, because a virus scanner or a cloud backup can hold the file.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match fs::rename(from, to) {
            Err(_) if tries < RENAME_TRIES => {
                tries += 1;
                thread::sleep(RENAME_PAUSE);
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{os::windows::fs::OpenOptionsExt, process::Command};

    use ::eq::{Filter, FilterKind};

    use super::*;
    use crate::{eq_import, eq_setup::testing::TempApo};

    fn profile() -> EqProfile {
        let filter = Filter {
            enabled: true,
            kind: FilterKind::Pk,
            fc: 1000.0,
            gain_db: 6.0,
            q: 1.41,
        };
        EqProfile {
            id: "1".into(),
            name: "Tai nghe Ân".into(),
            preamp_db: -4.5,
            auto_preamp: false,
            filters: vec![
                filter,
                Filter {
                    enabled: false,
                    kind: FilterKind::Lsc,
                    fc: 62.5,
                    gain_db: -3.25,
                    q: 0.7,
                },
                Filter {
                    kind: FilterKind::Hp,
                    gain_db: 0.0,
                    ..filter
                },
            ],
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn file_names() {
        for (name, expected) in [
            ("HD 600 v1.2", "HD 600 v1.2.txt"),
            ("Tai nghe của Ân – đỏ", "Tai nghe của Ân – đỏ.txt"),
            (r#"a<b>c:d"e/f\g|h?i*j"#, "a_b_c_d_e_f_g_h_i_j.txt"),
            ("tab\there", "tab_here.txt"),
            ("Bass...", "Bass.txt"),
            ("Bass. . ", "Bass.txt"),
            ("???", "___.txt"),
            ("...", "EQ.txt"),
            ("", "EQ.txt"),
            ("CON", "_CON.txt"),
            ("nul", "_nul.txt"),
            ("Com1", "_Com1.txt"),
            ("LPT³", "_LPT³.txt"),
            ("NUL.old", "_NUL.old.txt"),
            ("aux .x", "_aux .x.txt"),
            ("CON.", "_CON.txt"),
            ("Console", "Console.txt"),
            ("COM10", "COM10.txt"),
            ("COM", "COM.txt"),
        ] {
            assert_eq!(file_name(name), expected, "{name:?}");
        }
    }

    #[test]
    fn the_text_is_the_one_for_apo_with_crlf() {
        assert_eq!(
            text_of(&profile()).unwrap(),
            "Preamp: -4.5 dB\r\n\
             Filter 1: ON PK Fc 1000 Hz Gain 6.0 dB Q 1.41\r\n\
             Filter 2: OFF LSC Fc 62.5 Hz Gain -3.25 dB Q 0.7\r\n\
             Filter 3: ON HPQ Fc 1000 Hz Q 1.41\r\n"
        );
    }

    #[test]
    fn an_automatic_preamp_becomes_its_number() {
        let mut profile = profile();
        profile.auto_preamp = true;
        profile.filters.truncate(1);
        assert!(text_of(&profile)
            .unwrap()
            .starts_with("Preamp: -6.0 dB\r\n"));
    }

    #[test]
    fn bad_values_are_not_exported() {
        let mut bad = profile();
        bad.filters[1].gain_db = 31.0;
        assert_eq!(
            text_of(&bad),
            Err("The EQ was not exported: the gain is out of range.".into())
        );
    }

    #[test]
    fn an_exported_file_can_be_imported() {
        let tmp = TempApo::new("export-import");
        let path = tmp.path().join(file_name(&profile().name));
        save(&path, &text_of(&profile()).unwrap(), None).unwrap();
        let picked = eq_import::read(&path).unwrap();
        assert_eq!(picked.preamp_db, Some(-4.5));
        assert_eq!(picked.filters, profile().filters);
        let json = serde_json::to_value(picked).unwrap();
        assert_eq!(json["name"], "Tai nghe Ân");
        assert_eq!(json["skipped"], serde_json::json!([]));
    }

    #[test]
    fn a_file_is_replaced_and_nothing_else_is_left() {
        let apo = TempApo::new("export-apo");
        let tmp = TempApo::new("export-replace");
        let path = tmp.path().join("a.txt");
        for text in ["a longer text", "short"] {
            save(&path, text, Some(apo.path())).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(names(tmp.path()), ["a.txt", "config.txt"]);
    }

    #[test]
    fn files_in_apos_folder_are_refused() {
        let apo = TempApo::new("Export-Refused");
        let other = TempApo::new("export-refused-other");
        fs::create_dir(apo.path().join("Sub")).unwrap();
        // Unlike a symbolic link, a junction needs no special rights.
        let link = other.path().join("link");
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, apo.path()])
            .output()
            .unwrap();
        assert!(made.status.success());

        let upper = PathBuf::from(apo.path().to_string_lossy().to_uppercase());
        let apo_name = apo.path().file_name().unwrap();
        for path in [
            apo.path().join("new.txt"),
            apo.path().join("config.txt"),
            apo.path().join(r"Sub\new.txt"),
            upper.join("NEW.TXT"),
            other.path().join("..").join(apo_name).join("new.txt"),
            link.join("new.txt"),
            link.join(r"Sub\new.txt"),
        ] {
            let result = save(&path, "text", Some(apo.path()));
            assert_eq!(result, Err(APO_FOLDER.into()), "{path:?}");
        }
        // APO's folder can be behind a link too.
        assert!(save(&apo.path().join("new.txt"), "text", Some(&link)).is_err());
        assert_eq!(names(apo.path()), ["Sub", "config.txt"]);

        // Out of the folder again, and a folder whose name only starts the same.
        save(
            &apo.path().join(r"..\resonance-out.txt"),
            "x",
            Some(&apo.path().join("Sub")),
        )
        .unwrap();
        fs::remove_file(apo.path().with_file_name("resonance-out.txt")).unwrap();
        fs::create_dir(other.path().join("config")).unwrap();
        fs::create_dir(other.path().join("config2")).unwrap();
        let path = other.path().join(r"config2\a.txt");
        save(&path, "text", Some(&other.path().join("config"))).unwrap();
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let tmp = TempApo::new("export-failed");
        let path = tmp.path().join("a.txt");
        fs::write(&path, "old").unwrap();
        // Lets others read, but not replace.
        let held = File::options().read(true).share_mode(1).open(&path);
        assert!(save(&path, "new", None)
            .unwrap_err()
            .contains("Nothing was changed"));
        drop(held);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(names(tmp.path()), ["a.txt", "config.txt"]);

        let missing = tmp.path().join(r"no such folder\a.txt");
        assert_eq!(save(&missing, "new", None), Err(NOT_WRITTEN.into()));
    }
}
