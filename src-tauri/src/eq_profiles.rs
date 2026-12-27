//! The EQ profiles: commands, and writing the one in effect to Equalizer APO (FR-24..26).
//!
//! Lock order: the profiles first, then `eq_setup::WriteLock`.

use std::{
    io,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use ::eq::{
    response::{curve, effective_preamp_db, CurvePoint, CURVE_POINTS},
    EqProfile, Filter, OutOfRange,
};
use serde::Serialize;
use settings::{EqStore, Error, Problem, NAME_MAX_CHARS};
use tauri::{AppHandle, Manager};

use crate::eq_setup;

const FAILED: &str = "Could not change the EQ profiles. Try again.";

/// Opened at first use: a command can come before the app's setup hook has run.
#[derive(Default)]
pub struct Profiles(Mutex<Option<Open>>);

pub struct Open {
    store: EqStore,
    /// Why APO does not have the current text. `None` too while APO is not connected.
    apply_error: Option<String>,
    /// APO still uses an older `active.txt`, which the start left alone.
    unapplied: bool,
}

/// What the UI gets from every command here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EqProfiles {
    profiles: Vec<EqProfile>,
    selected: String,
    bypass: bool,
    notice: Option<String>,
    apply_error: Option<String>,
    unapplied: bool,
}

/// What the UI needs to draw a profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EqResponse {
    /// Without the preamp.
    points: Vec<CurvePoint>,
    /// The preamp in effect, automatic or manual.
    preamp_db: f64,
}

enum Action {
    Create {
        name: String,
        from: Option<String>,
    },
    /// Adds the profile and selects it. Its id is ignored.
    Import(EqProfile),
    Save(EqProfile),
    Delete(String),
    Select(String),
    Bypass(bool),
}

impl Profiles {
    /// Runs `f` with the profiles locked. `open` runs before it under the same lock, the first
    /// time only.
    fn with<T>(&self, open: impl FnOnce() -> Open, f: impl FnOnce(&mut Open) -> T) -> T {
        // The store replaces its data in one step, so a panic elsewhere leaves it usable.
        let mut guard: MutexGuard<_> = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        f(guard.get_or_insert_with(open))
    }
}

impl Open {
    /// Also does the work of the app's start, so that the first answer already has its result.
    ///
    /// Saved profiles are written to APO with `write`. Without them `Flat` would replace the EQ
    /// that APO still has, and without its preamp the sound can get louder. So then `differs`
    /// only checks whether APO uses another text.
    fn new(
        store: EqStore,
        write: impl FnOnce(&str) -> Result<(), String>,
        differs: impl FnOnce(&str) -> Result<bool, String>,
    ) -> Self {
        if let Some(problem) = store.problem() {
            log::error!("EQ profiles: {problem}");
        }
        let mut open = Self {
            store,
            apply_error: None,
            unapplied: false,
        };
        if open.store.loaded_from_file() {
            open.apply(write);
        } else {
            // A failed check is already in the log.
            open.unapplied = open.text().and_then(|text| differs(&text)).unwrap_or(false);
        }
        open
    }

    fn view(&self) -> EqProfiles {
        EqProfiles {
            profiles: self.store.profiles().to_vec(),
            selected: self.store.selected().to_owned(),
            bypass: self.store.bypass(),
            notice: self.store.problem().map(notice),
            apply_error: self.apply_error.clone(),
            unapplied: self.unapplied,
        }
    }

    /// The text that APO must have now.
    fn text(&self) -> Result<String, String> {
        match self.store.selected_profile() {
            Some(profile) if !self.store.bypass() => profile_text(profile),
            _ => Ok(::eq::apo::BYPASS_TEXT.into()),
        }
    }

    /// Runs a setup or restore with the text that APO must have now.
    pub fn change_connection<T>(
        &mut self,
        change: impl FnOnce(&str) -> Result<T, String>,
    ) -> Result<T, String> {
        let result = change(&self.text()?)?;
        self.applied();
        Ok(result)
    }

    fn apply(&mut self, write: impl FnOnce(&str) -> Result<(), String>) {
        match self.text().and_then(|text| write(&text)) {
            Ok(()) => self.applied(),
            Err(error) => self.apply_error = Some(error),
        }
    }

    /// `active.txt` was written, or APO does not use it.
    fn applied(&mut self) {
        self.apply_error = None;
        self.unapplied = false;
    }

    /// Runs the action, then `write` if the text in effect can have changed.
    fn run(
        &mut self,
        action: Action,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<EqProfiles, String> {
        let store = &mut self.store;
        let active = !store.bypass();
        let (result, apply) = match action {
            Action::Create { name, from } => (store.create(&name, from.as_deref()), false),
            Action::Import(profile) => (store.add_selected(profile), active),
            Action::Save(profile) => {
                let apply = active && profile.id == store.selected();
                (store.save(profile), apply)
            }
            Action::Delete(id) => {
                let apply = active && id == store.selected();
                (store.delete(&id), apply)
            }
            // Also for the profile that is already selected: a way to try again after an error.
            Action::Select(id) => (store.select(&id), active),
            Action::Bypass(on) => (store.set_bypass(on), true),
        };
        result.map_err(|error| {
            log::error!("EQ profiles not changed: {error}");
            error_text(&error)
        })?;
        if apply {
            self.apply(write);
        }
        Ok(self.view())
    }

    /// Writes a profile that is not saved, if the saved one with its id is in effect.
    ///
    /// Changes nothing here: a save follows, and its result is the one that counts.
    fn preview(
        &self,
        profile: &EqProfile,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        check(profile).map_err(|error| format!("The EQ was not applied: the {error}."))?;
        if self.store.bypass() || profile.id != self.store.selected() {
            return Ok(());
        }
        write(&profile_text(profile)?)
    }
}

fn profile_text(profile: &EqProfile) -> Result<String, String> {
    ::eq::apo::write(profile).map_err(|error| {
        log::error!("the EQ profile cannot be written: {error}");
        format!("The EQ was not applied: {error}.")
    })
}

/// Locks the profiles, opens them if needed, and runs `f`. Take `eq_setup::WriteLock` only
/// inside `f`, never before.
pub fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Open) -> T) -> T {
    let open = || {
        Open::new(
            open_store(app),
            |text| eq_setup::write_active(app, text),
            eq_setup::active_differs,
        )
    };
    app.state::<Profiles>().with(open, f)
}

fn open_store(app: &AppHandle) -> EqStore {
    match data_dir(app) {
        Ok(dir) => EqStore::open(dir),
        Err(error) => EqStore::in_memory(Problem::Unreadable(io::Error::other(error))),
    }
}

pub fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    // Lets a developer run the app without touching the real profiles.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("RESONANCE_DATA_DIR") {
        return Ok(dir.into());
    }
    app.path().app_data_dir()
}

/// Opens the profiles in the background, unless a command was faster; see `Open::new`.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || with(&app, |_| ()));
}

async fn run(app: AppHandle, action: Action) -> Result<EqProfiles, String> {
    tauri::async_runtime::spawn_blocking(move || {
        with(&app, |open| {
            open.run(action, |text| eq_setup::write_active(&app, text))
        })
    })
    .await
    .map_err(|_| FAILED.to_string())?
}

#[tauri::command]
pub async fn eq_profiles(app: AppHandle) -> Result<EqProfiles, String> {
    tauri::async_runtime::spawn_blocking(move || with(&app, |open| open.view()))
        .await
        .map_err(|_| "Could not read the EQ profiles.".to_string())
}

#[tauri::command]
pub async fn eq_create(
    app: AppHandle,
    name: String,
    from: Option<String>,
) -> Result<EqProfiles, String> {
    run(app, Action::Create { name, from }).await
}

/// Adds what `eq_import_pick` found and selects it. Without a preamp it gets the automatic one.
#[tauri::command(rename_all = "snake_case")]
pub async fn eq_import(
    app: AppHandle,
    name: String,
    preamp_db: Option<f64>,
    filters: Vec<Filter>,
) -> Result<EqProfiles, String> {
    run(app, import(name, preamp_db, filters)).await
}

fn import(name: String, preamp_db: Option<f64>, filters: Vec<Filter>) -> Action {
    Action::Import(EqProfile {
        id: String::new(),
        name,
        preamp_db: preamp_db.unwrap_or(0.0),
        auto_preamp: preamp_db.is_none(),
        filters,
    })
}

#[tauri::command]
pub async fn eq_save(app: AppHandle, profile: EqProfile) -> Result<EqProfiles, String> {
    run(app, Action::Save(profile)).await
}

#[tauri::command]
pub async fn eq_delete(app: AppHandle, id: String) -> Result<EqProfiles, String> {
    run(app, Action::Delete(id)).await
}

#[tauri::command]
pub async fn eq_select(app: AppHandle, id: String) -> Result<EqProfiles, String> {
    run(app, Action::Select(id)).await
}

#[tauri::command]
pub async fn eq_bypass(app: AppHandle, on: bool) -> Result<EqProfiles, String> {
    run(app, Action::Bypass(on)).await
}

/// Lets the sound follow while a value is dragged. Only `eq_save` keeps the values.
#[tauri::command]
pub async fn eq_preview(app: AppHandle, profile: EqProfile) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        with(&app, |open| {
            open.preview(&profile, |text| eq_setup::write_active(&app, text))
        })
    })
    .await
    .map_err(|_| "The EQ was not applied.".to_string())?
}

/// Takes a whole profile, so that it also works for one that is not saved. Does not use the store.
#[tauri::command(async)]
pub fn eq_response(profile: EqProfile) -> Result<EqResponse, String> {
    check(&profile).map_err(|error| format!("The curve cannot be shown: the {error}."))?;
    Ok(EqResponse {
        points: curve(&profile.filters, CURVE_POINTS),
        preamp_db: effective_preamp_db(&profile),
    })
}

/// Also checks a manual preamp that is not in use.
pub fn check(profile: &EqProfile) -> Result<(), OutOfRange> {
    ::eq::check_preamp(profile.preamp_db)?;
    profile.filters.iter().try_for_each(|filter| filter.check())
}

fn notice(problem: &Problem) -> String {
    match problem {
        Problem::Damaged { renamed_to, .. } => format!(
            "The file with your EQ profiles was damaged, so Resonance started a new one. \
             The old file is kept as {renamed_to}."
        ),
        Problem::NewerVersion(_) => "Your EQ profiles were saved by a newer version of Resonance. \
             Update Resonance to use them. Changes made now are lost when you close it."
            .into(),
        Problem::Unreadable(_) => "Could not read your saved EQ profiles. \
             Changes made now are lost when you close Resonance."
            .into(),
    }
}

fn error_text(error: &Error) -> String {
    match error {
        Error::NoSuchProfile => "This EQ profile no longer exists.".into(),
        Error::BadName => format!("The name must have 1 to {NAME_MAX_CHARS} characters."),
        Error::OutOfRange(error) => format!("Not saved: the {error}."),
        Error::LastProfile => "The last EQ profile cannot be deleted.".into(),
        Error::NoIdsLeft => FAILED.into(),
        Error::Save { .. } => "Could not save the EQ profiles. Nothing was changed.".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ::apo::ApoConfig;
    use ::eq::{apo::BYPASS_TEXT, FilterKind};
    use serde_json::json;

    use super::*;
    use crate::eq_setup::{differs_if_connected, set_up, testing::TempApo, write_if_connected};

    /// Profiles and an APO folder, both in one temp folder.
    struct Fixture {
        tmp: TempApo,
        apo: ApoConfig,
        open: Open,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let tmp = TempApo::new(name);
            let apo = ApoConfig::at(tmp.path());
            let open = open(&apo);
            Self { tmp, apo, open }
        }

        /// Connected, with a profile "Loud" (id 2) that is not selected.
        fn connected(name: &str) -> Self {
            let mut f = Self::new(name);
            f.apo.setup("old text").unwrap();
            f.run(create("Loud")).unwrap();
            f.run(Action::Save(loud(6.0))).unwrap();
            f
        }

        fn run(&mut self, action: Action) -> Result<EqProfiles, String> {
            let apo = &self.apo;
            self.open
                .run(action, |text| write_if_connected(Some(apo), text))
        }

        fn preview(&self, profile: &EqProfile) -> Result<(), String> {
            self.open
                .preview(profile, |text| write_if_connected(Some(&self.apo), text))
        }

        /// Starts the app again.
        fn start(&mut self) {
            self.open = open(&self.apo);
        }

        fn unapplied(&self) -> bool {
            self.open.view().unapplied
        }

        /// Not selected yet, so APO has "old text" and the app "Flat".
        fn unapplied_start(name: &str) -> Self {
            let mut f = Self::new(name);
            f.apo.setup("old text").unwrap();
            f.start();
            assert!(f.unapplied());
            f
        }

        fn eq_json(&self) -> PathBuf {
            self.tmp.path().join(r"data\eq.json")
        }

        fn active(&self) -> String {
            fs::read_to_string(self.tmp.active()).unwrap()
        }
    }

    /// Opens the profiles in the folder `data` beside APO's config.
    fn open(apo: &ApoConfig) -> Open {
        Open::new(
            EqStore::open(apo.dir().join("data")),
            |text| write_if_connected(Some(apo), text),
            |text| differs_if_connected(Some(apo), text),
        )
    }

    fn create(name: &str) -> Action {
        Action::Create {
            name: name.into(),
            from: None,
        }
    }

    fn select(id: &str) -> Action {
        Action::Select(id.into())
    }

    fn loud(gain_db: f64) -> EqProfile {
        EqProfile {
            id: "2".into(),
            name: "Loud".into(),
            preamp_db: -6.0,
            auto_preamp: false,
            filters: vec![Filter {
                enabled: true,
                kind: FilterKind::Pk,
                fc: 1000.0,
                gain_db,
                q: 1.0,
            }],
        }
    }

    const FLAT_TEXT: &str = "Preamp: 0.0 dB\n";
    const LOUD_TEXT: &str = "Preamp: -6.0 dB\nFilter 1: ON PK Fc 1000 Hz Gain 6.0 dB Q 1\n";

    #[test]
    fn the_state_for_the_ui() {
        let f = Fixture::new("view");
        assert_eq!(
            serde_json::to_value(f.open.view()).unwrap(),
            json!({
                "profiles": [{
                    "id": "1", "name": "Flat", "preamp_db": 0.0, "auto_preamp": true, "filters": []
                }],
                "selected": "1",
                "bypass": false,
                "notice": null,
                "apply_error": null,
                "unapplied": false,
            })
        );
    }

    #[test]
    fn only_changes_in_effect_are_written() {
        let mut f = Fixture::connected("in-effect");
        // Creating and saving a profile that is not selected wrote nothing.
        assert_eq!(f.active(), "old text");

        f.run(select("2")).unwrap();
        assert_eq!(f.active(), LOUD_TEXT);
        f.run(Action::Save(loud(3.0))).unwrap();
        assert!(f.active().contains("Gain 3.0 dB"));
        f.run(Action::Delete("2".into())).unwrap();
        assert_eq!(f.active(), FLAT_TEXT);

        f.run(create("Other")).unwrap();
        fs::write(f.tmp.active(), "marker").unwrap();
        f.run(Action::Delete("3".into())).unwrap();
        assert_eq!(f.active(), "marker");
    }

    #[test]
    fn an_import_is_selected_and_sounds_like_the_file() {
        let mut f = Fixture::connected("import");
        let read = |text: &str| {
            let parsed = ::eq::apo::parse(text);
            import("File".into(), parsed.preamp_db, parsed.filters)
        };
        let view = f.run(read(LOUD_TEXT)).unwrap();
        assert_eq!(view.selected, "3");
        assert!(!view.profiles[2].auto_preamp);
        assert_eq!(f.active(), LOUD_TEXT);

        // Without a preamp: the automatic one.
        let (_, filters) = LOUD_TEXT.split_once('\n').unwrap();
        let view = f.run(read(&filters.replace("6.0", "9.0"))).unwrap();
        assert!(view.profiles[3].auto_preamp);
        assert!(f.active().starts_with("Preamp: -9.0 dB\n"));
    }

    #[test]
    fn an_import_while_bypassed_is_not_heard() {
        let mut f = Fixture::connected("import-bypassed");
        f.run(Action::Bypass(true)).unwrap();
        let view = f
            .run(import("File".into(), Some(-6.0), loud(6.0).filters))
            .unwrap();
        assert!(view.bypass && view.selected == "3");
        assert_eq!(f.active(), BYPASS_TEXT);
        f.run(Action::Bypass(false)).unwrap();
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn an_export_while_bypassed_has_the_whole_eq() {
        let mut f = Fixture::connected("export-bypassed");
        f.run(select("2")).unwrap();
        let view = f.run(Action::Bypass(true)).unwrap();
        assert_eq!(f.active(), BYPASS_TEXT);
        let text = crate::eq_export::text_of(&view.profiles[1]).unwrap();
        assert_eq!(text, LOUD_TEXT.replace('\n', "\r\n"));
    }

    #[test]
    fn a_failed_import_changes_nothing() {
        let mut f = Fixture::connected("import-failed");
        let before = f.open.view();
        let bad = import("File".into(), Some(13.0), Vec::new());
        assert!(f.run(bad).is_err());
        assert_eq!(f.open.view(), before);
        assert_eq!(f.active(), "old text");
    }

    #[test]
    fn bypass_wins_until_it_is_off() {
        let mut f = Fixture::connected("bypass");
        f.run(select("2")).unwrap();
        assert!(f.run(Action::Bypass(true)).unwrap().bypass);
        assert_eq!(f.active(), BYPASS_TEXT);

        fs::write(f.tmp.active(), "marker").unwrap();
        f.run(Action::Save(loud(3.0))).unwrap();
        f.run(select("1")).unwrap();
        f.run(select("2")).unwrap();
        assert_eq!(f.active(), "marker");

        f.run(Action::Bypass(false)).unwrap();
        assert!(f.active().contains("Gain 3.0 dB"));
    }

    #[test]
    fn start_writes_the_saved_profile() {
        let mut f = Fixture::connected("start");
        f.run(select("2")).unwrap();
        fs::write(f.tmp.active(), "changed while closed").unwrap();

        f.start();
        assert_eq!(f.open.view().apply_error, None);
        assert!(!f.unapplied());
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn the_first_answer_has_the_result_of_the_start() {
        let f = Fixture::connected("first-answer");
        let answer = |profiles: &Profiles| profiles.with(|| open(&f.apo), |open| open.view());

        // A failed write.
        fs::remove_file(f.tmp.active()).unwrap();
        fs::create_dir(f.tmp.active()).unwrap();
        assert!(answer(&Profiles::default()).apply_error.is_some());
        fs::remove_dir(f.tmp.active()).unwrap();

        // An older EQ.
        fs::remove_file(f.eq_json()).unwrap();
        fs::write(f.tmp.active(), "old text").unwrap();
        let profiles = Profiles::default();
        assert!(answer(&profiles).unapplied);

        // The start work runs only once.
        let again = profiles.with(|| panic!("opened twice"), |open| open.view());
        assert!(again.unapplied);
    }

    #[test]
    fn a_first_start_leaves_active_txt_alone() {
        let mut f = Fixture::new("first-start");
        f.apo.setup("old text").unwrap();
        f.start();
        assert!(!f.open.store.loaded_from_file());
        assert!(f.unapplied());
        assert_eq!(f.active(), "old text");
    }

    #[test]
    fn a_first_start_without_an_older_eq_is_not_unapplied() {
        // Not connected, but with an `active.txt`.
        let mut f = Fixture::new("no-older-eq");
        f.apo.write_active("old text").unwrap();
        f.start();
        assert!(!f.unapplied());

        // Connected, with the same text.
        f.apo.write_active(FLAT_TEXT).unwrap();
        f.apo.setup(FLAT_TEXT).unwrap();
        f.start();
        assert!(!f.unapplied());

        // Without `active.txt`.
        fs::remove_file(f.tmp.active()).unwrap();
        f.start();
        assert!(!f.unapplied());

        // The check fails: Windows denies reading a folder as a file.
        fs::create_dir(f.tmp.active()).unwrap();
        f.start();
        assert!(!f.unapplied());
    }

    #[test]
    fn unapplied_ends_with_a_successful_write() {
        let mut f = Fixture::unapplied_start("unapplied-select");
        // Creating writes nothing.
        assert!(f.run(create("Other")).unwrap().unapplied);
        assert!(!f.run(select("1")).unwrap().unapplied);
        assert_eq!(f.active(), FLAT_TEXT);

        let mut f = Fixture::unapplied_start("unapplied-bypass");
        assert!(!f.run(Action::Bypass(true)).unwrap().unapplied);
        assert_eq!(f.active(), BYPASS_TEXT);
    }

    #[test]
    fn unapplied_ends_with_a_setup_or_restore() {
        let failed = |_: &str| Err::<(), _>("failed".to_string());

        let mut f = Fixture::unapplied_start("unapplied-setup");
        assert!(f.open.change_connection(failed).is_err());
        assert!(f.unapplied());
        let apo = &f.apo;
        f.open
            .change_connection(|text| set_up(apo, text).map_err(|e| e.to_string()))
            .unwrap();
        assert!(!f.unapplied());
        assert_eq!(f.active(), FLAT_TEXT);

        let mut f = Fixture::unapplied_start("unapplied-restore");
        let apo = &f.apo;
        f.open
            .change_connection(|_| apo.restore().map_err(|e| e.to_string()))
            .unwrap();
        assert!(!f.unapplied());
    }

    #[test]
    fn unapplied_stays_after_a_failed_write() {
        let mut f = Fixture::unapplied_start("unapplied-failed");
        fs::remove_file(f.tmp.active()).unwrap();
        fs::create_dir(f.tmp.active()).unwrap();
        let view = f.run(select("1")).unwrap();
        assert!(view.apply_error.is_some());
        assert!(view.unapplied);

        fs::remove_dir(f.tmp.active()).unwrap();
        let view = f.run(select("1")).unwrap();
        assert_eq!(view.apply_error, None);
        assert!(!view.unapplied);
    }

    #[test]
    fn starts_after_a_damaged_file_leave_active_txt_alone() {
        let mut f = Fixture::connected("start-damaged");
        fs::write(f.eq_json(), "{").unwrap();
        f.start();
        assert!(f.open.view().notice.is_some());
        assert!(f.unapplied());
        assert_eq!(f.active(), "old text");

        // The damaged file was renamed, so now there is none.
        f.start();
        assert_eq!(f.open.view().notice, None);
        assert!(f.unapplied());
        assert_eq!(f.active(), "old text");

        f.run(select("1")).unwrap();
        assert_eq!(f.active(), FLAT_TEXT);
    }

    #[test]
    fn a_start_with_a_newer_or_unreadable_file_leaves_active_txt_alone() {
        let mut f = Fixture::connected("start-in-memory");
        fs::write(f.eq_json(), r#"{ "version": 2 }"#).unwrap();
        f.start();
        assert!(f.open.view().notice.unwrap().contains("newer version"));
        assert!(f.unapplied());
        assert_eq!(f.active(), "old text");

        fs::remove_file(f.eq_json()).unwrap();
        // Windows denies reading a folder as a file.
        fs::create_dir(f.eq_json()).unwrap();
        f.start();
        assert!(f.open.view().notice.unwrap().contains("Could not read"));
        assert!(f.unapplied());
        assert_eq!(f.active(), "old text");
    }

    #[test]
    fn a_second_eq_does_not_stop_writing() {
        let mut f = Fixture::connected("other-content");
        fs::write(
            f.tmp.config(),
            "Include: Resonance\\active.txt\r\nInclude: peace.txt\r\n",
        )
        .unwrap();
        f.run(select("2")).unwrap();
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn not_connected_or_not_installed_is_no_error() {
        let mut f = Fixture::new("not-connected");
        assert_eq!(f.run(Action::Bypass(true)).unwrap().apply_error, None);
        assert!(!f.tmp.active().exists());
        let view = f
            .open
            .run(select("1"), |text| write_if_connected(None, text))
            .unwrap();
        assert_eq!(view.apply_error, None);
    }

    #[test]
    fn a_failed_write_is_reported_but_the_change_is_saved() {
        let mut f = Fixture::connected("failed-write");
        // Windows refuses to replace a folder with a file.
        fs::remove_file(f.tmp.active()).unwrap();
        fs::create_dir(f.tmp.active()).unwrap();
        let view = f.run(select("2")).unwrap();
        assert_eq!(view.selected, "2");
        assert!(view.apply_error.unwrap().contains("did not allow"));
        // It stays until a write works.
        assert!(f.run(create("Other")).unwrap().apply_error.is_some());

        fs::remove_dir(f.tmp.active()).unwrap();
        assert_eq!(f.run(select("2")).unwrap().apply_error, None);
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn a_rejected_change_writes_nothing() {
        let mut f = Fixture::connected("rejected");
        assert_eq!(
            f.run(select("9")),
            Err("This EQ profile no longer exists.".into())
        );
        let bad = EqProfile {
            id: "1".into(),
            ..loud(31.0)
        };
        assert_eq!(
            f.run(Action::Save(bad)),
            Err("Not saved: the gain is out of range.".into())
        );
        assert_eq!(f.active(), "old text");
    }

    #[test]
    fn a_preview_writes_only_active_txt() {
        let mut f = Fixture::connected("preview");
        f.run(select("2")).unwrap();
        let view = f.open.view();
        let saved = fs::read(f.eq_json()).unwrap();

        f.preview(&loud(3.0)).unwrap();
        assert_eq!(f.active(), LOUD_TEXT.replace("Gain 6.0", "Gain 3.0"));
        assert_eq!(f.open.view(), view);
        assert_eq!(fs::read(f.eq_json()).unwrap(), saved);

        // The next start goes back to the saved profile.
        f.start();
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn a_preview_of_a_profile_that_is_not_in_effect_writes_nothing() {
        let mut f = Fixture::connected("preview-not-in-effect");
        // "Flat" is selected.
        f.preview(&loud(3.0)).unwrap();
        assert_eq!(f.active(), "old text");

        f.run(select("2")).unwrap();
        f.run(Action::Bypass(true)).unwrap();
        f.preview(&loud(3.0)).unwrap();
        assert_eq!(f.active(), BYPASS_TEXT);
    }

    #[test]
    fn a_preview_rejects_bad_values() {
        let mut f = Fixture::connected("preview-bad");
        f.run(select("2")).unwrap();
        assert_eq!(
            f.preview(&loud(31.0)),
            Err("The EQ was not applied: the gain is out of range.".into())
        );
        assert_eq!(f.active(), LOUD_TEXT);
    }

    #[test]
    fn a_preview_leaves_the_messages_alone() {
        let mut f = Fixture::unapplied_start("preview-unapplied");
        let flat = f.open.store.selected_profile().unwrap().clone();
        f.preview(&flat).unwrap();
        assert_eq!(f.active(), FLAT_TEXT);
        assert!(f.unapplied());

        // A failed write.
        fs::remove_file(f.tmp.active()).unwrap();
        fs::create_dir(f.tmp.active()).unwrap();
        assert!(f.preview(&flat).is_err());
        assert_eq!(f.open.view().apply_error, None);

        // A write that works does not hide an earlier failure.
        assert!(f.run(select("1")).unwrap().apply_error.is_some());
        fs::remove_dir(f.tmp.active()).unwrap();
        f.preview(&flat).unwrap();
        assert!(f.open.view().apply_error.is_some());
    }

    #[test]
    fn the_response_has_the_curve_and_the_preamp_in_effect() {
        let manual = eq_response(loud(9.0)).unwrap();
        assert_eq!(manual.points, curve(&loud(9.0).filters, CURVE_POINTS));
        let highest = manual.points.iter().map(|p| p.gain_db).fold(0.0, f64::max);
        // The preamp of -6 dB is not in the curve.
        assert!((highest - 9.0).abs() < 0.01, "{highest}");
        assert_eq!(manual.preamp_db, -6.0);

        let auto = EqProfile {
            auto_preamp: true,
            ..loud(9.0)
        };
        assert_eq!(eq_response(auto).unwrap().preamp_db, -9.0);
    }

    #[test]
    fn the_response_as_json() {
        let json = serde_json::to_value(eq_response(loud(0.0)).unwrap()).unwrap();
        assert_eq!(json["preamp_db"], json!(-6.0));
        assert_eq!(json["points"][0], json!({ "freq": 20.0, "gain_db": 0.0 }));
    }

    #[test]
    fn the_response_rejects_bad_values() {
        let with = |change: fn(&mut EqProfile)| {
            let mut profile = loud(6.0);
            change(&mut profile);
            eq_response(profile).unwrap_err()
        };
        assert_eq!(
            with(|p| p.filters[0].gain_db = 31.0),
            "The curve cannot be shown: the gain is out of range."
        );
        assert!(with(|p| p.filters[0].fc = 0.0).contains("frequency"));
        assert!(with(|p| p.preamp_db = 13.0).contains("preamp"));
        // Also in a filter that is off, and not only in the first one.
        assert!(with(|p| {
            let mut off = p.filters[0];
            off.enabled = false;
            off.q = 0.0;
            p.filters.push(off);
        })
        .contains("Q"));
    }

    #[test]
    fn a_damaged_file_gives_a_notice() {
        let mut f = Fixture::connected("notice");
        fs::write(f.eq_json(), "{").unwrap();
        f.start();
        assert!(f
            .open
            .view()
            .notice
            .unwrap()
            .contains("eq-damaged-001.json"));
    }
}
