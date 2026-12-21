//! T-004 spike: AutoEQ results index + LRCLIB lookup.
//!
//! Usage: `cargo run -- autoeq` | `cargo run -- lyrics` | `cargo run` (both).

use std::{collections::BTreeMap, thread, time::Duration};

use anyhow::{bail, Context, Result};
use reqwest::{blocking::Client, StatusCode};
use serde::Deserialize;

const RAW_BASE: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results";
const LRCLIB: &str = "https://lrclib.net/api";
const USER_AGENT: &str = "lyrics-spike/0.1 (desktop music companion, synced lyrics lookup)";
const AUTOEQ_DELAY: Duration = Duration::from_millis(200);
const LRCLIB_DELAY: Duration = Duration::from_millis(1000);
const SEARCH_TERMS: [&str; 2] = ["Moondrop", "Truthear"];
/// Besides the search matches, also read every Nth profile to see more filter types.
const SAMPLE_EVERY: usize = 100;

struct Song {
    artist: &'static str,
    title: &'static str,
    album: &'static str,
    secs: u32,
}

const fn song(artist: &'static str, title: &'static str, album: &'static str, secs: u32) -> Song {
    Song {
        artist,
        title,
        album,
        secs,
    }
}

const SONGS: [Song; 5] = [
    song("54 Ultra", "Upside Down", "Upside Down - Single", 196),
    song("Cigarettes After Sex", "Hentai", "Cry", 285),
    song("The Strokes", "Ode To The Mets", "The New Abnormal", 352),
    song("The Weeknd", "Die For You", "Starboy", 260),
    song("Tame Impala", "The Less I Know the Better", "Currents", 219),
];

// ---------------------------------------------------------------- AutoEQ

#[derive(Debug, PartialEq)]
struct Entry {
    name: String,
    source: String,
    rig: Option<String>,
    /// Relative to `results/`, still percent-encoded as in the index.
    path: String,
}

impl Entry {
    /// `<path>/<last path segment> ParametricEQ.txt`. The segment is already encoded.
    fn parametric_url(&self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or(&self.path);
        format!("{RAW_BASE}/{}/{file}%20ParametricEQ.txt", self.path)
    }
}

/// Parses `- [Name](./source/rig/Name%20encoded) by Source on Rig` ("on Rig" optional).
fn parse_line(line: &str) -> Option<Entry> {
    let rest = line.trim_end().strip_prefix("- [")?;
    let (name, rest) = rest.split_once("](./")?;
    // The path may hold unescaped parentheses but never a space, so the first
    // ") by " is the one that closes the link.
    let (path, by) = rest.split_once(") by ")?;
    let (source, rig) = match by.split_once(" on ") {
        Some((source, rig)) => (source, Some(rig.to_string())),
        None => (by, None),
    };
    if name.is_empty() || path.is_empty() || path.contains(' ') || source.is_empty() {
        return None;
    }
    Some(Entry {
        name: name.to_string(),
        source: source.to_string(),
        rig,
        path: path.to_string(),
    })
}

/// Returns the entries and every list line that did not parse.
fn parse_index(text: &str) -> (Vec<Entry>, Vec<&str>) {
    let mut entries = Vec::new();
    let mut unparsed = Vec::new();
    for line in text.lines().filter(|l| l.starts_with('-')) {
        match parse_line(line) {
            Some(e) => entries.push(e),
            None => unparsed.push(line),
        }
    }
    (entries, unparsed)
}

/// Filter type of a `Filter 1: ON PK Fc 20 Hz Gain -1.0 dB Q 0.7` line.
fn filter_type(line: &str) -> Option<&str> {
    let (_, rest) = line.strip_prefix("Filter ")?.split_once(':')?;
    let mut words = rest.split_whitespace();
    words.next()?; // ON / OFF
    words.next()
}

fn get_text(client: &Client, url: &str) -> Result<Option<String>> {
    let resp = client.get(url).send()?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(resp.error_for_status()?.text()?))
}

fn run_autoeq(client: &Client) -> Result<()> {
    let url = format!("{RAW_BASE}/INDEX.md");
    let resp = client.get(&url).send()?.error_for_status()?;
    let etag = resp.headers().get("etag").cloned();
    let text = resp.text()?;
    let (entries, unparsed) = parse_index(&text);
    println!(
        "index: {url}\n  {} bytes, ETag {etag:?}\n  {} entries, {} unparsed list lines",
        text.len(),
        entries.len(),
        unparsed.len()
    );
    for line in &unparsed {
        println!("  UNPARSED: {line}");
    }
    if entries.is_empty() {
        bail!("index format changed: no entries parsed");
    }

    let mut matches = Vec::new();
    for term in SEARCH_TERMS {
        let needle = term.to_lowercase();
        let found: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.name.to_lowercase().contains(&needle))
            .collect();
        println!("\n\"{term}\": {} matches", found.len());
        for e in &found {
            let rig = e.rig.as_deref().unwrap_or("-");
            println!("  {} | {} | {rig}", e.name, e.source);
        }
        matches.extend(found);
    }

    let first = matches.first().context("no match to download")?;
    let url = first.parametric_url();
    let body = get_text(client, &url)?.with_context(|| format!("404: {url}"))?;
    println!("\nsample file: {url}\n{body}");

    let mut types: BTreeMap<String, usize> = BTreeMap::new();
    let (mut files, mut missing) = (0, Vec::new());
    for e in matches
        .iter()
        .copied()
        .chain(entries.iter().step_by(SAMPLE_EVERY))
    {
        thread::sleep(AUTOEQ_DELAY);
        let url = e.parametric_url();
        match get_text(client, &url)? {
            Some(body) => {
                files += 1;
                for t in body.lines().filter_map(filter_type) {
                    *types.entry(t.to_string()).or_default() += 1;
                }
            }
            None => missing.push(url),
        }
    }
    println!("filter types over {files} files: {types:?}");
    println!("ParametricEQ 404s: {}", missing.len());
    for url in &missing {
        println!("  {url}");
    }
    Ok(())
}

// ---------------------------------------------------------------- LRCLIB

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    album_name: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl Track {
    fn kind(&self) -> &'static str {
        let has = |s: &Option<String>| s.as_deref().is_some_and(|s| !s.trim().is_empty());
        if has(&self.synced_lyrics) {
            "synced"
        } else if has(&self.plain_lyrics) {
            "plain"
        } else if self.instrumental {
            "instrumental"
        } else {
            "none"
        }
    }

    fn describe(&self) -> String {
        format!(
            "{} (album {:?}, {} s)",
            self.kind(),
            self.album_name.as_deref().unwrap_or(""),
            self.duration.unwrap_or(0.0)
        )
    }
}

/// `/api/get`; `None` means 404.
fn lrclib_get(client: &Client, s: &Song, album: Option<&str>, secs: u32) -> Result<Option<Track>> {
    thread::sleep(LRCLIB_DELAY);
    let secs = secs.to_string();
    let mut query = vec![
        ("artist_name", s.artist),
        ("track_name", s.title),
        ("duration", secs.as_str()),
    ];
    if let Some(album) = album {
        query.push(("album_name", album));
    }
    let resp = client.get(format!("{LRCLIB}/get")).query(&query).send()?;
    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(
        &resp.error_for_status()?.text()?,
    )?))
}

fn lrclib_search(client: &Client, s: &Song) -> Result<Vec<Track>> {
    thread::sleep(LRCLIB_DELAY);
    let resp = client
        .get(format!("{LRCLIB}/search"))
        .query(&[("artist_name", s.artist), ("track_name", s.title)])
        .send()?;
    Ok(serde_json::from_str(&resp.error_for_status()?.text()?)?)
}

fn strip_release_suffix(album: &str) -> &str {
    album
        .strip_suffix(" - Single")
        .or_else(|| album.strip_suffix(" - EP"))
        .unwrap_or(album)
}

fn show(label: &str, track: &Option<Track>) {
    let result = track.as_ref().map_or("404".to_string(), Track::describe);
    println!("  {label:<28} {result}");
}

fn run_lyrics(client: &Client) -> Result<()> {
    // Is a User-Agent required? One request without any, and the rate-limit headers.
    let bare = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let resp = bare
        .get(format!("{LRCLIB}/search"))
        .query(&[
            ("track_name", SONGS[1].title),
            ("artist_name", SONGS[1].artist),
        ])
        .send()?;
    println!("without User-Agent: {}", resp.status());
    for (name, value) in resp.headers() {
        println!("  {name}: {value:?}");
    }

    for s in &SONGS {
        println!("\n{} - {} [{}, {} s]", s.artist, s.title, s.album, s.secs);
        let mut albums = vec![("get, album as shown", Some(s.album))];
        let stripped = strip_release_suffix(s.album);
        if stripped != s.album {
            albums.push(("get, album stripped", Some(stripped)));
        }
        albums.push(("get, no album", None));

        // Duration tolerance is measured on the first variant that hits.
        let mut hit = None;
        for (label, album) in albums {
            let track = lrclib_get(client, s, album, s.secs)?;
            show(label, &track);
            if let (None, Some(t)) = (&hit, &track) {
                hit = Some((album, t.duration));
            }
        }

        let found = lrclib_search(client, s)?;
        let synced = found.iter().filter(|t| t.kind() == "synced").count();
        println!("  search: {} results, {synced} synced", found.len());
        let distance = |t: &Track| (t.duration.unwrap_or(f64::MAX) - f64::from(s.secs)).abs();
        let closest = found
            .iter()
            .filter(|t| t.kind() == "synced")
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        if let Some(t) = closest {
            println!("  search, closest synced       {}", t.describe());
        }

        let Some((album, Some(theirs))) = hit else {
            println!("  no /api/get hit: duration tolerance not tested");
            continue;
        };
        println!("  duration ours {} s, LRCLIB {theirs} s", s.secs);
        // Offsets from LRCLIB's own duration, so the result shows the server's tolerance.
        let base = theirs.round() as u32;
        for offset in [-3i32, -2, 2, 3] {
            let secs = base.saturating_add_signed(offset);
            let track = lrclib_get(client, s, album, secs)?;
            show(&format!("get, LRCLIB {offset:+} s ({secs})"), &track);
        }
        for secs in [s.secs - 3, s.secs + 3] {
            let track = lrclib_get(client, s, album, secs)?;
            show(&format!("get, ours -> {secs} s"), &track);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(30))
        .build()?;
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode != "lyrics" {
        run_autoeq(&client)?;
    }
    if mode != "autoeq" {
        run_lyrics(&client)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_source_with_rig() {
        let e = parse_line(
            "- [1Custom SA02](./crinacle/711%20in-ear/1Custom%20SA02) by crinacle on 711",
        )
        .unwrap();
        assert_eq!(e.name, "1Custom SA02");
        assert_eq!(e.source, "crinacle");
        assert_eq!(e.rig.as_deref(), Some("711"));
        assert_eq!(e.path, "crinacle/711%20in-ear/1Custom%20SA02");
    }

    #[test]
    fn parses_source_without_rig() {
        let e = parse_line("- [X](./oratory1990/in-ear/X) by oratory1990").unwrap();
        assert_eq!(e.source, "oratory1990");
        assert_eq!(e.rig, None);
    }

    #[test]
    fn keeps_unescaped_parentheses_in_path() {
        let e = parse_line(
            "- [1MORE Aero (ANC Off)](./HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)) by HypetheSonics on GRAS RA0045",
        )
        .unwrap();
        assert_eq!(e.name, "1MORE Aero (ANC Off)");
        assert_eq!(
            e.path,
            "HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)"
        );
        assert_eq!(e.rig.as_deref(), Some("GRAS RA0045"));
        assert!(e.parametric_url().ends_with(
            "/1MORE%20Aero%20(ANC%20Off)/1MORE%20Aero%20(ANC%20Off)%20ParametricEQ.txt"
        ));
    }

    #[test]
    fn reports_unparsed_list_lines() {
        let (entries, unparsed) = parse_index("# Index\ntext\n- broken\n- [A](./s/A) by S\n");
        assert_eq!(entries.len(), 1);
        assert_eq!(unparsed, ["- broken"]);
    }

    #[test]
    fn reads_filter_type() {
        assert_eq!(
            filter_type("Filter 1: ON LSC Fc 105 Hz Gain 6.0 dB Q 0.70"),
            Some("LSC")
        );
        assert_eq!(filter_type("Preamp: -6.0 dB"), None);
    }

    #[test]
    fn strips_single_and_ep() {
        assert_eq!(strip_release_suffix("Upside Down - Single"), "Upside Down");
        assert_eq!(strip_release_suffix("Cry"), "Cry");
    }
}
