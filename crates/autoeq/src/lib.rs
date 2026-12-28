//! Headphone EQs from the AutoEQ results (FR-30, FR-31, FR-32): find one by name, download it, and
//! keep the index and the downloads on disk, so that they also work offline.
//!
//! No error or log line here says what was searched for or downloaded.

mod cache;
mod http;
mod index;
mod search;

use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use eq::apo::{self, ParsedEq};
use serde::Serialize;

use cache::{Cache, IndexInfo, Results};
use http::{Http, Https, Response};
use search::Entries;

pub use index::Entry;

const MAX_AGE_SECS: u64 = 30 * 24 * 60 * 60;
/// The index has about 8,850. Far fewer means that it is not the index or that its format changed.
const MIN_ENTRIES: usize = 1_000;
const INDEX_LIMIT: u64 = 5_000_000;
const EQ_LIMIT: u64 = 100_000;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no connection: {0}")]
    Unreachable(String),
    #[error("HTTP status {0}")]
    Status(u16),
    /// The server does not have it (404).
    #[error("not found on the server")]
    NotFound,
    #[error("not in the index")]
    NotInIndex,
    #[error("bad data: {0}")]
    BadData(&'static str),
    #[error("larger than {0} bytes")]
    TooLarge(u64),
}

/// The index in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct IndexStatus {
    pub entries: usize,
    /// When it was last known to be current, in seconds since 1970. `None` if that was lost.
    pub date: Option<u64>,
    /// True if it should have been refreshed, but that failed.
    pub stale: bool,
}

struct Index {
    entries: Entries,
    /// `None` if `index.json` was damaged.
    info: Option<IndexInfo>,
}

impl Index {
    /// `None` if there are too few entries.
    fn new(text: &str, info: Option<IndexInfo>) -> Option<Self> {
        let (entries, unreadable) = index::parse(text);
        log::info!(
            "AutoEQ index: {} entries, {unreadable} unreadable lines",
            entries.len()
        );
        (entries.len() >= MIN_ENTRIES).then(|| Self {
            entries: Entries::new(entries),
            info,
        })
    }

    fn is_current(&self, now: u64) -> bool {
        // A date in the future comes from a wrong clock and says nothing.
        self.info
            .as_ref()
            .and_then(|info| now.checked_sub(info.date))
            .is_some_and(|age| age <= MAX_AGE_SECS)
    }

    fn status(&self, stale: bool) -> IndexStatus {
        IndexStatus {
            entries: self.entries.len(),
            date: self.info.as_ref().map(|info| info.date),
            stale,
        }
    }
}

/// All methods except `open` block, for up to 30 seconds per download.
pub struct AutoEq {
    http: Box<dyn Http>,
    cache: Cache,
    /// Seconds since 1970.
    clock: Box<dyn Fn() -> u64 + Send>,
    index: Option<Index>,
    results: Option<Results>,
}

impl AutoEq {
    /// Keeps its files in `dir`. Reads and downloads nothing yet.
    pub fn open(dir: impl Into<PathBuf>, user_agent: &str) -> Self {
        let clock = || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        };
        Self::with(
            dir.into(),
            Box::new(Https::new(user_agent)),
            Box::new(clock),
        )
    }

    fn with(dir: PathBuf, http: Box<dyn Http>, clock: Box<dyn Fn() -> u64 + Send>) -> Self {
        Self {
            http,
            cache: Cache::new(dir),
            clock,
            index: None,
            results: None,
        }
    }

    /// Gets the index ready: from the cache, or downloaded if there is none, if it is older than
    /// 30 days, or if `refresh` is set. If the download fails, an old index stays in use and the
    /// status says `stale`.
    pub fn load(&mut self, refresh: bool) -> Result<IndexStatus> {
        if self.index.is_none() {
            self.index = self
                .cache
                .index()
                .and_then(|(text, info)| Index::new(&text, info));
        }
        let now = (self.clock)();
        if let Some(index) = &self.index {
            if !refresh && index.is_current(now) {
                return Ok(index.status(false));
            }
        }
        match (self.download_index(now), &self.index) {
            (Ok(status), _) => Ok(status),
            (Err(e), Some(index)) => {
                log::warn!("AutoEQ index not refreshed: {e}");
                Ok(index.status(true))
            }
            (Err(e), None) => Err(e),
        }
    }

    /// At most 50 entries, best first; none for an empty query. Uses the index in memory, however
    /// old it is, and calls `load` only if there is none.
    pub fn search(&mut self, query: &str) -> Result<Vec<Entry>> {
        Ok(self.entries()?.search(query))
    }

    /// The parametric EQ of the entry with this path, with at least one filter. It is downloaded
    /// only once.
    pub fn fetch(&mut self, path: &str) -> Result<ParsedEq> {
        let entry = self.entries()?.find(path).ok_or(Error::NotInIndex)?;
        let url = entry.parametric_url();

        let results = self.results.get_or_insert_with(|| self.cache.results());
        if let Some(eq) = results.get(path).and_then(|text| parse_eq(text)) {
            return Ok(eq);
        }
        let Response::Content { text, .. } = self.http.get(&url, None, EQ_LIMIT)? else {
            return Err(Error::BadData("unexpected 304"));
        };
        let eq = parse_eq(&text).ok_or(Error::BadData("an EQ without filters"))?;
        results.insert(path.to_owned(), text);
        self.cache.save_results(results);
        Ok(eq)
    }

    fn entries(&mut self) -> Result<&Entries> {
        if self.index.is_none() {
            self.load(false)?;
        }
        // `load` leaves an index behind whenever it succeeds.
        self.index
            .as_ref()
            .map(|index| &index.entries)
            .ok_or(Error::BadData("no index"))
    }

    /// Changes nothing if it fails.
    fn download_index(&mut self, now: u64) -> Result<IndexStatus> {
        let url = format!("{}/INDEX.md", index::RAW_BASE);
        let old_info = self.index.as_ref().and_then(|index| index.info.as_ref());
        let etag = old_info.and_then(|info| info.etag.as_deref());
        match self.http.get(&url, etag, INDEX_LIMIT)? {
            Response::NotModified => {
                let index = self.index.as_mut();
                let Some((index, mut info)) = index.and_then(|i| i.info.take().map(|o| (i, o)))
                else {
                    return Err(Error::BadData("unexpected 304"));
                };
                info.date = now;
                self.cache.save_index_info(&info);
                index.info = Some(info);
                Ok(index.status(false))
            }
            Response::Content { text, etag } => {
                let info = IndexInfo {
                    etag,
                    date: now,
                    bytes: text.len(),
                };
                let index = Index::new(&text, Some(info.clone()))
                    .ok_or(Error::BadData("an index with too few entries"))?;
                self.cache.save_index(&text, &info);
                Ok(self.index.insert(index).status(false))
            }
        }
    }
}

/// `None` without filters.
fn parse_eq(text: &str) -> Option<ParsedEq> {
    Some(apo::parse(text)).filter(|eq| !eq.filters.is_empty())
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs, process,
        sync::{
            atomic::{AtomicU32, AtomicU64, Ordering},
            Arc, Mutex,
        },
        time::Instant,
    };

    use super::*;
    use crate::cache::{INDEX, INDEX_INFO, RESULTS};

    const HD600: &str = "oratory1990/over-ear/Sennheiser%20HD%20600";
    const EQ: &str = "Preamp: -6.1 dB\n\
        Filter 1: ON LSC Fc 105 Hz Gain 6.5 dB Q 0.70\n\
        Filter 2: ON PK Fc 130 Hz Gain -2.7 dB Q 0.49\n";
    const DAY: u64 = 24 * 60 * 60;
    const START: u64 = 1_800_000_000;

    /// A cache folder that does not exist yet, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            Self(env::temp_dir().join(format!("resonance-autoeq-{}-{id}", process::id())))
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }

        fn write(&self, file: &str, content: &str) {
            fs::create_dir_all(&self.0).unwrap();
            fs::write(self.0.join(file), content).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    enum Answer {
        Offline,
        Status(u16),
        /// Content and its ETag.
        Content(String, &'static str),
    }

    /// A server with one answer for every request, and a clock.
    #[derive(Clone)]
    struct World(Arc<WorldState>);

    struct WorldState {
        answer: Mutex<Answer>,
        /// URL and ETag of each request.
        requests: Mutex<Vec<(String, Option<String>)>>,
        now: AtomicU64,
    }

    impl World {
        fn new(answer: Answer) -> Self {
            Self(Arc::new(WorldState {
                answer: Mutex::new(answer),
                requests: Mutex::default(),
                now: AtomicU64::new(START),
            }))
        }

        fn open(&self, tmp: &TempDir) -> AutoEq {
            let world = self.clone();
            let clock = move || world.0.now.load(Ordering::Relaxed);
            AutoEq::with(tmp.0.clone(), Box::new(self.clone()), Box::new(clock))
        }

        fn answer(&self, answer: Answer) {
            *self.0.answer.lock().unwrap() = answer;
        }

        fn set_time(&self, now: u64) {
            self.0.now.store(now, Ordering::Relaxed);
        }

        /// The requests since the last call.
        fn requests(&self) -> Vec<(String, Option<String>)> {
            std::mem::take(&mut self.0.requests.lock().unwrap())
        }
    }

    impl Http for World {
        fn get(&self, url: &str, etag: Option<&str>, limit: u64) -> Result<Response> {
            let request = (url.to_owned(), etag.map(str::to_owned));
            self.0.requests.lock().unwrap().push(request);
            match &*self.0.answer.lock().unwrap() {
                Answer::Offline => Err(Error::Unreachable("test".into())),
                Answer::Status(404) => Err(Error::NotFound),
                Answer::Status(status) => Err(Error::Status(*status)),
                Answer::Content(_, new) if etag == Some(new) => Ok(Response::NotModified),
                Answer::Content(text, _) if text.len() as u64 > limit => {
                    Err(Error::TooLarge(limit))
                }
                Answer::Content(text, new) => Ok(Response::Content {
                    text: text.clone(),
                    etag: Some((*new).to_owned()),
                }),
            }
        }
    }

    /// An index with the HD 600 and `count - 1` other entries.
    fn index_text(count: usize) -> String {
        let mut text = format!("# Index\n\n- [Sennheiser HD 600](./{HD600}) by oratory1990\n");
        for i in 1..count {
            text += &format!("- [Test {i}](./tester/in-ear/Test%20{i}) by tester on 711\n");
        }
        text
    }

    fn index_answer(count: usize, etag: &'static str) -> Answer {
        Answer::Content(index_text(count), etag)
    }

    fn status(entries: usize, date: u64, stale: bool) -> IndexStatus {
        IndexStatus {
            entries,
            date: Some(date),
            stale,
        }
    }

    /// The index was downloaded at `START` with the ETag "a".
    fn with_index() -> (TempDir, World) {
        let tmp = TempDir::new();
        let world = World::new(index_answer(1000, "a"));
        world.open(&tmp).load(false).unwrap();
        world.requests();
        (tmp, world)
    }

    #[test]
    fn open_does_nothing() {
        let tmp = TempDir::new();
        let world = World::new(Answer::Offline);
        world.open(&tmp);
        assert!(world.requests().is_empty());
        AutoEq::open(&tmp.0, "not valid \n");
        assert!(!tmp.0.exists());
    }

    #[test]
    fn the_index_is_downloaded_once() {
        let tmp = TempDir::new();
        let world = World::new(index_answer(1000, "a"));
        let mut autoeq = world.open(&tmp);
        assert_eq!(autoeq.load(false).unwrap(), status(1000, START, false));
        let url = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results/INDEX.md";
        assert_eq!(world.requests(), [(url.to_owned(), None)]);

        world.answer(Answer::Offline);
        for mut autoeq in [autoeq, world.open(&tmp)] {
            assert_eq!(autoeq.load(false).unwrap(), status(1000, START, false));
            assert_eq!(autoeq.search("hd600").unwrap()[0].path, HD600);
        }
        assert!(world.requests().is_empty());
    }

    #[test]
    fn an_old_index_is_refreshed() {
        let (tmp, world) = with_index();
        world.set_time(START + 30 * DAY);
        world.open(&tmp).load(false).unwrap();
        assert!(world.requests().is_empty());

        // 304: only the date changes.
        let now = START + 30 * DAY + 1;
        world.set_time(now);
        let mut autoeq = world.open(&tmp);
        assert_eq!(autoeq.load(false).unwrap(), status(1000, now, false));
        assert_eq!(world.requests()[0].1.as_deref(), Some("a"));
        for mut autoeq in [autoeq, world.open(&tmp)] {
            assert_eq!(autoeq.load(false).unwrap(), status(1000, now, false));
        }
        assert!(world.requests().is_empty());

        // 200: a new index, here on request.
        world.answer(index_answer(1001, "b"));
        let mut autoeq = world.open(&tmp);
        assert_eq!(autoeq.load(true).unwrap(), status(1001, now, false));
        autoeq.load(true).unwrap();
        let etags: Vec<_> = world.requests().into_iter().map(|r| r.1).collect();
        assert_eq!(etags, [Some("a".to_owned()), Some("b".to_owned())]);
        assert_eq!(tmp.read(INDEX), index_text(1001));
    }

    #[test]
    fn a_date_in_the_future_counts_as_old() {
        let (tmp, world) = with_index();
        world.set_time(START - DAY);
        let loaded = world.open(&tmp).load(false).unwrap();
        assert_eq!(loaded, status(1000, START - DAY, false));
        assert_eq!(world.requests().len(), 1);
    }

    #[test]
    fn a_failed_refresh_keeps_the_old_index() {
        let (tmp, world) = with_index();
        let now = START + 31 * DAY;
        world.set_time(now);
        let files = [tmp.read(INDEX), tmp.read(INDEX_INFO)];
        for answer in [
            Answer::Offline,
            Answer::Status(404),
            Answer::Status(500),
            index_answer(999, "b"),
            Answer::Content("x".repeat(5_000_001), "b"),
        ] {
            world.answer(answer);
            let mut autoeq = world.open(&tmp);
            assert_eq!(autoeq.load(false).unwrap(), status(1000, START, true));
            // Searching does not try again.
            assert_eq!(autoeq.search("hd600").unwrap().len(), 1);
            assert_eq!(world.requests().len(), 1);
            assert_eq!([tmp.read(INDEX), tmp.read(INDEX_INFO)], files);
        }
        world.answer(index_answer(1000, "a"));
        assert_eq!(
            world.open(&tmp).load(false).unwrap(),
            status(1000, now, false)
        );
    }

    #[test]
    fn without_any_index_a_failure_is_an_error() {
        let tmp = TempDir::new();
        let world = World::new(Answer::Offline);
        let mut autoeq = world.open(&tmp);
        assert!(matches!(autoeq.load(false), Err(Error::Unreachable(_))));
        assert!(matches!(autoeq.search("a"), Err(Error::Unreachable(_))));
        assert!(matches!(autoeq.fetch(HD600), Err(Error::Unreachable(_))));
        world.answer(Answer::Status(404));
        assert!(matches!(autoeq.load(false), Err(Error::NotFound)));
        world.answer(Answer::Status(503));
        assert!(matches!(autoeq.load(false), Err(Error::Status(503))));
        world.answer(index_answer(999, "a"));
        assert!(matches!(autoeq.load(false), Err(Error::BadData(_))));
        world.answer(Answer::Content("x".repeat(5_000_001), "a"));
        assert!(matches!(
            autoeq.load(false),
            Err(Error::TooLarge(5_000_000))
        ));
        assert!(!tmp.0.exists());
    }

    #[test]
    fn a_damaged_index_is_downloaded_again() {
        for damaged in ["", "\0\0\0", &index_text(999)] {
            let (tmp, world) = with_index();
            tmp.write(INDEX, damaged);
            let loaded = world.open(&tmp).load(false).unwrap();
            assert_eq!(loaded, status(1000, START, false));
            // Without the ETag, or the answer would be 304.
            assert_eq!(world.requests()[0].1, None);
            assert_eq!(tmp.read(INDEX), index_text(1000));
        }
    }

    #[test]
    fn a_damaged_index_info_loses_only_the_date() {
        let other_size = r#"{"etag":"a","date":1800000000,"bytes":5}"#;
        for damaged in ["", "{", "{}", other_size] {
            let (tmp, world) = with_index();
            tmp.write(INDEX_INFO, damaged);
            world.answer(Answer::Offline);
            let mut autoeq = world.open(&tmp);
            let loaded = autoeq.load(false).unwrap();
            assert_eq!((loaded.date, loaded.stale), (None, true), "{damaged}");

            world.answer(index_answer(1000, "a"));
            assert_eq!(autoeq.load(false).unwrap(), status(1000, START, false));
            assert_eq!(world.requests().pop().unwrap().1, None);
            world.open(&tmp).load(false).unwrap();
            assert!(world.requests().is_empty(), "{damaged}");
        }
    }

    #[test]
    fn an_eq_is_downloaded_once() {
        let (tmp, world) = with_index();
        world.answer(Answer::Content(EQ.into(), "e"));
        let mut autoeq = world.open(&tmp);
        let eq = autoeq.fetch(HD600).unwrap();
        assert_eq!((eq.preamp_db, eq.filters.len()), (Some(-6.1), 2));
        let requests = world.requests();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].0.ends_with(
            "/results/oratory1990/over-ear/Sennheiser%20HD%20600/Sennheiser%20HD%20600%20ParametricEQ.txt"
        ));

        world.answer(Answer::Offline);
        assert_eq!(autoeq.fetch(HD600).unwrap(), eq);
        assert_eq!(world.open(&tmp).fetch(HD600).unwrap(), eq);
        assert!(world.requests().is_empty());

        // The second EQ is added to the first.
        world.answer(Answer::Content(EQ.into(), "e"));
        world.open(&tmp).fetch("tester/in-ear/Test%201").unwrap();
        assert_eq!(Cache::new(tmp.0.clone()).results().len(), 2);
    }

    #[test]
    fn only_paths_in_the_index_are_fetched() {
        let (tmp, world) = with_index();
        let mut autoeq = world.open(&tmp);
        for path in [
            "",
            "x",
            "../../secret",
            "oratory1990/over-ear/Sennheiser HD 600",
        ] {
            assert!(matches!(autoeq.fetch(path), Err(Error::NotInIndex)));
        }
        assert!(world.requests().is_empty());
    }

    #[test]
    fn a_failed_eq_download_is_not_kept() {
        let (tmp, world) = with_index();
        let mut autoeq = world.open(&tmp);
        world.answer(Answer::Offline);
        assert!(matches!(autoeq.fetch(HD600), Err(Error::Unreachable(_))));
        world.answer(Answer::Status(404));
        assert!(matches!(autoeq.fetch(HD600), Err(Error::NotFound)));
        world.answer(Answer::Content("Preamp: -6 dB\n".into(), "e"));
        assert!(matches!(autoeq.fetch(HD600), Err(Error::BadData(_))));
        world.answer(Answer::Content("x".repeat(100_001), "e"));
        assert!(matches!(autoeq.fetch(HD600), Err(Error::TooLarge(100_000))));
        assert!(!tmp.0.join(RESULTS).exists());
        world.answer(Answer::Content(EQ.into(), "e"));
        autoeq.fetch(HD600).unwrap();
    }

    #[test]
    fn damaged_results_are_replaced() {
        let no_filters = format!(r#"{{"{HD600}":"Preamp: 0 dB"}}"#);
        for damaged in ["", "{", r#"{"a":1}"#, &no_filters] {
            let (tmp, world) = with_index();
            tmp.write(RESULTS, damaged);
            world.answer(Answer::Content(EQ.into(), "e"));
            world.open(&tmp).fetch(HD600).unwrap();
            world.answer(Answer::Offline);
            world.open(&tmp).fetch(HD600).unwrap();
        }
    }

    #[test]
    fn works_without_a_cache() {
        // A file where the folder should be.
        let tmp = TempDir::new();
        tmp.write("file", "");
        let dir = TempDir(tmp.0.join("file"));
        let world = World::new(index_answer(1000, "a"));
        let mut autoeq = world.open(&dir);
        assert_eq!(autoeq.load(false).unwrap(), status(1000, START, false));
        world.answer(Answer::Content(EQ.into(), "e"));
        autoeq.fetch(HD600).unwrap();
        world.answer(Answer::Offline);
        autoeq.fetch(HD600).unwrap();
    }

    /// `cargo test --release -p autoeq -- --ignored --nocapture`
    #[test]
    #[ignore = "uses the network"]
    fn the_real_thing() {
        const USER_AGENT: &str = concat!(
            "Resonance/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/anpaan/Resonance)"
        );
        let tmp = TempDir::new();
        let mut online = AutoEq::open(&tmp.0, USER_AGENT);
        let first = online.load(false).unwrap();
        println!("{first:?}, {} bytes", tmp.read(INDEX).len());
        println!("unreadable lines: {}", index::parse(&tmp.read(INDEX)).1);
        println!("{}", tmp.read(INDEX_INFO));

        // The answer is 304 if the file is not written again.
        let written = || fs::metadata(tmp.0.join(INDEX)).unwrap().modified().unwrap();
        let before = written();
        assert!(!online.load(true).unwrap().stale);
        assert_eq!(written(), before);

        let check = |autoeq: &mut AutoEq| {
            let found = autoeq.search("hd 600").unwrap();
            assert_eq!(found[0].name, "Sennheiser HD 600");
            let entry = found.iter().find(|e| e.source == "oratory1990").unwrap();
            autoeq.fetch(&entry.path).unwrap()
        };
        let eq = check(&mut online);
        println!("{eq:?}");

        for query in [
            "hd 600",
            "hd600",
            "hd 600 oratory",
            "s",
            "sen",
            "moondrop aria",
            "senheiser",
        ] {
            let start = Instant::now();
            let found = online.search(query).unwrap();
            println!("{query:?}: {} in {:?}", found.len(), start.elapsed());
            for e in found.iter().take(4) {
                println!("    {} | {} | {:?}", e.name, e.source, e.rig);
            }
        }

        let world = World::new(Answer::Offline);
        world.set_time(first.date.unwrap() + DAY);
        assert_eq!(check(&mut world.open(&tmp)), eq);
        assert!(world.requests().is_empty());
    }
}
