//! Lookups with a fake LRCLIB and a fake clock.

use std::{collections::VecDeque, sync::Arc};

use serde_json::{json, Value};
use tempfile::TempDir;

use super::*;

const DAY: u64 = 24 * 60 * 60;

#[derive(Default)]
struct World {
    answers: VecDeque<Result<Option<String>>>,
    /// Path and query of each request.
    requests: Vec<String>,
    seconds: u64,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<World>>, Instant);

impl Http for Fake {
    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Option<String>> {
        let mut world = self.0.lock().unwrap();
        let query: Vec<_> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
        world.requests.push(format!("{path}?{}", query.join("&")));
        world.answers.pop_front().expect("one request too many")
    }
}

impl Clock for Fake {
    fn date(&self) -> u64 {
        1_800_000_000 + self.0.lock().unwrap().seconds
    }

    fn instant(&self) -> Instant {
        self.1 + Duration::from_secs(self.0.lock().unwrap().seconds)
    }
}

struct Test {
    client: Client,
    fake: Fake,
    _dir: TempDir,
}

impl Test {
    fn new(answers: Vec<Result<Option<String>>>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake(Arc::default(), Instant::now());
        let client = Client::with(
            dir.path().into(),
            Box::new(fake.clone()),
            Box::new(fake.clone()),
        );
        let test = Self {
            client,
            fake,
            _dir: dir,
        };
        test.answer(answers);
        test
    }

    /// The answers to the next requests.
    fn answer(&self, answers: Vec<Result<Option<String>>>) {
        self.fake.0.lock().unwrap().answers = answers.into();
    }

    fn wait(&self, seconds: u64) {
        self.fake.0.lock().unwrap().seconds += seconds;
    }

    fn lookup(&self) -> Result<Lyrics> {
        self.client.lookup(&track())
    }

    /// The requests since the last call. All answers must be used up.
    fn requests(&self) -> Vec<String> {
        let mut world = self.fake.0.lock().unwrap();
        assert!(world.answers.is_empty(), "too few requests");
        std::mem::take(&mut world.requests)
    }
}

fn track() -> Track {
    Track {
        title: "Secret Song".into(),
        artist: "Hidden Band".into(),
        album: "Covert Album".into(),
        duration: Duration::from_secs(200),
    }
}

const WITH_ALBUM: &str =
    "/api/get?track_name=Secret Song&artist_name=Hidden Band&album_name=Covert Album&duration=200";
const WITHOUT_ALBUM: &str = "/api/get?track_name=Secret Song&artist_name=Hidden Band&duration=200";
const SEARCH: &str = "/api/search?track_name=Secret Song&artist_name=Hidden Band";

fn record(synced: Option<&str>, plain: Option<&str>) -> Value {
    json!({
        "id": 1, "trackName": "Secret Song", "artistName": "Hidden Band", "albumName": "x",
        "duration": 200.0, "instrumental": false, "syncedLyrics": synced, "plainLyrics": plain,
    })
}

fn synced_record(text: &str) -> Value {
    record(Some(&format!("[00:01.00]{text}")), Some(text))
}

fn changed(mut record: Value, field: &str, value: impl Into<Value>) -> Value {
    record[field] = value.into();
    record
}

fn instrumental_record() -> Value {
    changed(record(None, None), "instrumental", true)
}

fn ok(value: Value) -> Result<Option<String>> {
    Ok(Some(value.to_string()))
}

fn synced(text: &str) -> Lyrics {
    Lyrics::Synced(vec![Line {
        ms: 1000,
        text: text.into(),
    }])
}

fn plain(text: &str) -> Lyrics {
    Lyrics::Plain(text.into())
}

fn offline() -> Result<Option<String>> {
    Err(Error::Offline("test".into()))
}

/// The result of a search with these records, after two 404.
fn search(records: Vec<Value>) -> Lyrics {
    let test = Test::new(vec![Ok(None), Ok(None), ok(records.into())]);
    let lyrics = test.lookup().unwrap();
    assert_eq!(test.requests(), [WITH_ALBUM, WITHOUT_ALBUM, SEARCH]);
    lyrics
}

#[test]
fn synced_with_album() {
    let test = Test::new(vec![ok(synced_record("a"))]);
    assert_eq!(test.lookup().unwrap(), synced("a"));
    assert_eq!(test.requests(), [WITH_ALBUM]);
}

#[test]
fn synced_without_album() {
    let test = Test::new(vec![ok(record(None, Some("p"))), ok(synced_record("a"))]);
    assert_eq!(test.lookup().unwrap(), synced("a"));
    assert_eq!(test.requests(), [WITH_ALBUM, WITHOUT_ALBUM]);
}

#[test]
fn an_empty_album_skips_the_first_step() {
    let test = Test::new(vec![ok(synced_record("a"))]);
    let track = Track {
        album: " ".into(),
        ..track()
    };
    assert_eq!(test.client.lookup(&track).unwrap(), synced("a"));
    assert_eq!(test.requests(), [WITHOUT_ALBUM]);
}

#[test]
fn a_long_track_is_only_searched() {
    let long = changed(synced_record("a"), "duration", 4000);
    let test = Test::new(vec![ok(json!([long]))]);
    let track = Track {
        duration: Duration::from_secs(4000),
        ..track()
    };
    assert_eq!(test.client.lookup(&track).unwrap(), synced("a"));
    assert_eq!(test.requests(), [SEARCH]);
}

#[test]
fn search_takes_the_closest_synced_record() {
    let at = |text, seconds: f64| changed(synced_record(text), "duration", seconds);
    let exact_but_plain = record(None, Some("p"));
    assert_eq!(
        search(vec![at("far", 202.0), at("near", 199.0), exact_but_plain]),
        synced("near")
    );
}

#[test]
fn search_ignores_other_songs() {
    let wrong = |field, value: Value| changed(synced_record("wrong"), field, value);
    assert_eq!(
        search(vec![
            wrong("trackName", "Other".into()),
            wrong("artistName", "Other".into()),
            wrong("trackName", "".into()),
            wrong("artistName", Value::Null),
            wrong("duration", 202.1.into()),
            wrong("duration", 197.9.into()),
            wrong("duration", Value::Null),
        ]),
        Lyrics::NotFound
    );
}

#[test]
fn search_accepts_longer_and_shorter_names() {
    let longer = changed(synced_record("a"), "trackName", "SECRET SONG (feat. X)");
    assert_eq!(search(vec![longer]), synced("a"));
    let shorter = changed(synced_record("a"), "artistName", "hidden");
    assert_eq!(search(vec![shorter]), synced("a"));
}

#[test]
fn the_first_plain_result_counts() {
    let test = Test::new(vec![
        ok(record(None, Some("first"))),
        ok(record(None, Some("second"))),
        ok(json!([record(None, Some("third"))])),
    ]);
    assert_eq!(test.lookup().unwrap(), plain("first"));
    assert_eq!(test.requests().len(), 3);
}

#[test]
fn plain_and_instrumental_from_the_search() {
    assert_eq!(
        search(vec![instrumental_record(), record(None, Some("p"))]),
        plain("p")
    );
    assert_eq!(search(vec![instrumental_record()]), Lyrics::Instrumental);
    assert_eq!(search(vec![record(None, Some(" "))]), Lyrics::NotFound);
}

#[test]
fn instrumental_from_get_ends_the_lookup() {
    let test = Test::new(vec![ok(instrumental_record())]);
    assert_eq!(test.lookup().unwrap(), Lyrics::Instrumental);
    assert_eq!(test.requests(), [WITH_ALBUM]);

    let test = Test::new(vec![ok(record(None, Some("p"))), ok(instrumental_record())]);
    assert_eq!(test.lookup().unwrap(), plain("p"));
    assert_eq!(test.requests().len(), 2);
}

#[test]
fn synced_lyrics_without_a_usable_line_are_plain() {
    let test = Test::new(vec![
        ok(record(Some("no times"), Some("p"))),
        Ok(None),
        ok(json!([])),
    ]);
    assert_eq!(test.lookup().unwrap(), plain("p"));
}

#[test]
fn an_incomplete_track_is_not_looked_up() {
    let test = Test::new(vec![]);
    let incomplete = [
        Track {
            title: " ".into(),
            ..track()
        },
        Track {
            artist: String::new(),
            ..track()
        },
        Track {
            duration: Duration::ZERO,
            ..track()
        },
    ];
    for track in incomplete {
        assert!(matches!(
            test.client.lookup(&track),
            Err(Error::IncompleteTrack)
        ));
    }
}

#[test]
fn errors_end_the_lookup_and_are_not_stored() {
    let test = Test::new(vec![offline()]);
    assert!(matches!(test.lookup(), Err(Error::Offline(_))));
    test.answer(vec![Ok(None), Err(Error::Timeout)]);
    assert!(matches!(test.lookup(), Err(Error::Timeout)));
    test.answer(vec![Err(Error::Status(500))]);
    assert!(matches!(test.lookup(), Err(Error::Status(500))));
    test.answer(vec![Ok(None), Ok(None), Ok(None)]);
    assert!(matches!(test.lookup(), Err(Error::Status(404))));
    test.answer(vec![ok(synced_record("a"))]);
    assert_eq!(test.lookup().unwrap(), synced("a"));
}

#[test]
fn bad_answers_do_not_show_the_song() {
    let bad_get = [
        "<html>Secret Song</html>".to_owned(),
        r#"{"message":"Secret Song"}"#.to_owned(),
        changed(record(None, None), "duration", "Secret Song").to_string(),
    ];
    for text in bad_get {
        let test = Test::new(vec![Ok(Some(text))]);
        let error = test.lookup().unwrap_err();
        assert!(matches!(error, Error::BadAnswer(_)), "{error}");
        let text = format!("{error} {error:?}");
        assert!(!text.contains("Secret"), "{text}");
    }
    let test = Test::new(vec![Ok(None), Ok(None), ok(json!({"Secret Song": 1}))]);
    let error = test.lookup().unwrap_err();
    assert!(!format!("{error} {error:?}").contains("Secret"));
}

#[test]
fn no_request_until_the_wait_after_a_429_is_over() {
    let test = Test::new(vec![Err(Error::RateLimited(Duration::from_secs(30)))]);
    let left = || match test.lookup() {
        Err(Error::RateLimited(wait)) => wait.as_secs(),
        other => panic!("{other:?}"),
    };
    assert_eq!(left(), 30);
    assert_eq!(test.requests().len(), 1);
    test.wait(29);
    assert_eq!(left(), 1);
    assert!(test.requests().is_empty());
    test.wait(1);
    test.answer(vec![ok(synced_record("a"))]);
    assert_eq!(test.lookup().unwrap(), synced("a"));
}

#[test]
fn plain_lyrics_survive_a_later_error_but_are_not_stored() {
    let test = Test::new(vec![ok(record(None, Some("p"))), offline()]);
    assert_eq!(test.lookup().unwrap(), plain("p"));
    test.answer(vec![ok(synced_record("a"))]);
    assert_eq!(test.lookup().unwrap(), synced("a"));
}

#[test]
fn synced_and_instrumental_stay() {
    for (answer, lyrics) in [
        (synced_record("a"), synced("a")),
        (instrumental_record(), Lyrics::Instrumental),
    ] {
        let test = Test::new(vec![ok(answer)]);
        assert_eq!(test.lookup().unwrap(), lyrics);
        test.wait(1000 * DAY);
        assert_eq!(test.lookup().unwrap(), lyrics);
        assert_eq!(test.requests().len(), 1);
    }
}

#[test]
fn not_found_and_plain_are_asked_again_after_a_week() {
    for (answer, lyrics) in [
        (Ok(None), Lyrics::NotFound),
        (ok(record(None, Some("p"))), plain("p")),
    ] {
        let test = Test::new(vec![answer, Ok(None), ok(json!([]))]);
        assert_eq!(test.lookup().unwrap(), lyrics);
        test.wait(7 * DAY - 1);
        assert_eq!(test.lookup().unwrap(), lyrics);
        assert_eq!(test.requests().len(), 3);

        test.wait(1);
        test.answer(vec![offline()]);
        assert_eq!(test.lookup().unwrap(), lyrics);
        assert_eq!(test.requests().len(), 1, "asked, and the old one used");

        test.answer(vec![ok(synced_record("a"))]);
        assert_eq!(test.lookup().unwrap(), synced("a"));
    }
}

#[test]
fn plain_lyrics_stay_when_the_server_no_longer_has_them() {
    let nothing = || vec![Ok(None), Ok(None), ok(json!([]))];
    let test = Test::new(nothing());
    test.answer(vec![ok(record(None, Some("p"))), Ok(None), ok(json!([]))]);
    assert_eq!(test.lookup().unwrap(), plain("p"));
    test.wait(7 * DAY);
    test.answer(nothing());
    assert_eq!(test.lookup().unwrap(), plain("p"));
    assert_eq!(test.lookup().unwrap(), plain("p"));
    assert_eq!(test.requests().len(), 6, "asked again only once");
}
