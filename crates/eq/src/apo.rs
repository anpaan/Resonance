//! Equalizer APO text: writer (FR-26, FR-27) and parser (FR-27).

use std::f64::consts::FRAC_1_SQRT_2;
use std::fmt::Write;

use crate::response::effective_preamp_db;
use crate::{check_preamp, EqProfile, Field, Filter, FilterKind, OutOfRange};

/// What is written while the EQ is bypassed (FR-26).
pub const BYPASS_TEXT: &str = "Preamp: 0 dB\n";

/// Q of `LP` and `HP` lines that have none.
const DEFAULT_PASS_Q: f64 = FRAC_1_SQRT_2;

/// Why a line was skipped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkipReason {
    #[error("LS/HS use the corner frequency; only LSC/HSC are supported")]
    CornerShelf,
    #[error("shelf with a slope is not supported")]
    ShelfSlope,
    #[error("shelf without Q is not supported")]
    ShelfWithoutQ,
    #[error("bandwidth in octaves is not supported")]
    BandwidthOct,
    #[error("filter type {0} is not supported")]
    UnsupportedType(String),
    #[error("command {0} is not supported")]
    UnsupportedCommand(String),
    #[error("{0} is missing")]
    Missing(Field),
    #[error("{0} is not a valid number")]
    BadNumber(Field),
    #[error(transparent)]
    OutOfRange(#[from] OutOfRange),
    #[error("only under a condition")]
    Conditional,
    #[error("only for some devices")]
    SomeDevices,
    #[error("only for some channels")]
    SomeChannels,
    #[error("not a valid Equalizer APO line")]
    Malformed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedLine {
    /// Counted from 1.
    pub line: usize,
    pub text: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedEq {
    /// Sum of the accepted `Preamp:` lines, `None` if there are none.
    pub preamp_db: Option<f64>,
    pub filters: Vec<Filter>,
    pub skipped: Vec<SkippedLine>,
}

/// Writes the profile with the preamp in effect. Fails on values that APO must not get.
pub fn write(profile: &EqProfile) -> Result<String, OutOfRange> {
    for filter in &profile.filters {
        filter.check()?;
    }
    let preamp = effective_preamp_db(profile);
    if !profile.auto_preamp {
        check_preamp(preamp)?;
    } else if !preamp.is_finite() {
        return Err(OutOfRange(Field::Preamp));
    }
    let mut out = format!("Preamp: {} dB\n", format_db(preamp));
    for (i, filter) in profile.filters.iter().enumerate() {
        let state = if filter.enabled { "ON" } else { "OFF" };
        let kind = match filter.kind {
            FilterKind::Pk => "PK",
            FilterKind::Lsc => "LSC",
            FilterKind::Hsc => "HSC",
            // `LP` and `HP` are APO's forms without Q.
            FilterKind::Lp => "LPQ",
            FilterKind::Hp => "HPQ",
        };
        let gain = if filter.kind.has_gain() {
            format!(" Gain {} dB", format_db(filter.gain_db))
        } else {
            String::new()
        };
        // Writing to a String cannot fail.
        let _ = writeln!(
            out,
            "Filter {}: {state} {kind} Fc {} Hz{gain} Q {}",
            i + 1,
            format_fc(filter.fc),
            format_q(filter.q)
        );
    }
    Ok(out)
}

/// At most one decimal: APO reads three decimals as a thousands group.
fn format_fc(fc: f64) -> String {
    let text = format!("{fc:.1}");
    text.strip_suffix(".0").unwrap_or(&text).to_owned()
}

/// One or two decimals.
fn format_db(db: f64) -> String {
    let text = format!("{db:.2}");
    let text = text.strip_suffix('0').unwrap_or(&text);
    if text == "-0.0" { "0.0" } else { text }.to_owned()
}

/// Up to three decimals.
fn format_q(q: f64) -> String {
    format!("{q:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

/// Reads APO text. Lines that cannot be used are listed in `skipped`, never dropped silently.
///
/// A `Device:`, `Channel:` or `If:` line is not listed itself, but each preamp and filter that it
/// limits.
pub fn parse(text: &str) -> ParsedEq {
    let mut parsed = ParsedEq::default();
    let mut limits = Limits::default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Err(reason) = parsed.add_line(trimmed, &mut limits) {
            parsed.skipped.push(SkippedLine {
                line: i + 1,
                text: trimmed.to_owned(),
                reason,
            });
        }
    }
    parsed
}

impl ParsedEq {
    fn add_line(&mut self, line: &str, limits: &mut Limits) -> Result<(), SkipReason> {
        match parse_line(line, limits)? {
            Line::Preamp(db) => {
                let sum = self.preamp_db.unwrap_or(0.0) + db;
                check_preamp(sum)?;
                self.preamp_db = Some(sum);
            }
            Line::Filter(filter) => self.filters.push(filter),
            Line::Nothing => {}
        }
        Ok(())
    }
}

enum Line {
    Preamp(f64),
    Filter(Filter),
    /// Adds no EQ: a `None` filter, `Device:`, `Channel:`, or a line of a condition.
    Nothing,
}

/// What the lines so far say about the lines after them.
#[derive(Default)]
struct Limits {
    target: Target,
    /// The `If:` blocks around the line, the outermost first.
    conditions: Vec<Condition>,
}

/// From the last `Device:` and `Channel:` lines.
#[derive(Clone, Copy, Default)]
struct Target {
    some_devices: bool,
    some_channels: bool,
}

/// Which branch runs is not known, so after `EndIf:` a limit counts if any way through has it.
struct Condition {
    /// The target where each branch starts.
    before: Target,
    /// The limits of all ways through so far, also the one without any branch.
    after: Target,
}

impl Target {
    fn or(self, other: Self) -> Self {
        Self {
            some_devices: self.some_devices || other.some_devices,
            some_channels: self.some_channels || other.some_channels,
        }
    }
}

impl Limits {
    /// Follows `If:`, `ElseIf:`, `Else:` and `EndIf:`. Returns whether it is one of them.
    fn follow_condition(&mut self, command: &str) -> bool {
        if command.eq_ignore_ascii_case("If") {
            self.conditions.push(Condition {
                before: self.target,
                after: self.target,
            });
        } else if ["ElseIf", "Else"]
            .iter()
            .any(|c| command.eq_ignore_ascii_case(c))
        {
            if let Some(condition) = self.conditions.last_mut() {
                condition.after = condition.after.or(self.target);
                self.target = condition.before;
            }
        } else if command.eq_ignore_ascii_case("EndIf") {
            if let Some(condition) = self.conditions.pop() {
                self.target = condition.after.or(self.target);
            }
        } else {
            return false;
        }
        true
    }

    /// Our profiles are always on, for all devices and channels, so limited lines cannot be used.
    fn check(&self) -> Result<(), SkipReason> {
        if !self.conditions.is_empty() {
            Err(SkipReason::Conditional)
        } else if self.target.some_devices {
            Err(SkipReason::SomeDevices)
        } else if self.target.some_channels {
            Err(SkipReason::SomeChannels)
        } else {
            Ok(())
        }
    }
}

fn parse_line(line: &str, limits: &mut Limits) -> Result<Line, SkipReason> {
    let (command, value) = line.split_once(':').ok_or(SkipReason::Malformed)?;
    let command = command.trim();
    if limits.follow_condition(command) {
        return Ok(Line::Nothing);
    }
    let is_limited = !value.trim().eq_ignore_ascii_case("all");
    if command.eq_ignore_ascii_case("Device") {
        limits.target.some_devices = is_limited;
        return Ok(Line::Nothing);
    }
    if command.eq_ignore_ascii_case("Channel") {
        limits.target.some_channels = is_limited;
        return Ok(Line::Nothing);
    }
    if command.eq_ignore_ascii_case("Preamp") {
        limits.check()?;
        return parse_preamp(value).map(Line::Preamp);
    }
    let is_filter = strip_prefix_ignore_case(command, "Filter")
        .is_some_and(|number| number.trim().chars().all(|c| c.is_ascii_digit()));
    if is_filter {
        match parse_filter(value) {
            Ok(Line::Nothing) => Ok(Line::Nothing),
            // The limit is the reason that matters, also for a filter with other problems.
            filter => limits.check().and(filter),
        }
    } else {
        Err(SkipReason::UnsupportedCommand(command.to_owned()))
    }
}

/// The number must come first: in `- 6 dB` or `1 250 dB`, the last part alone would be wrong.
fn parse_preamp(value: &str) -> Result<f64, SkipReason> {
    if value.trim().is_empty() {
        return Err(SkipReason::Missing(Field::Preamp));
    }
    let (number, rest) = split_number(value, false);
    if strip_prefix_ignore_case(rest.trim_start(), "dB").is_none() {
        return Err(SkipReason::BadNumber(Field::Preamp));
    }
    to_number(number, Field::Preamp)
}

fn parse_filter(value: &str) -> Result<Line, SkipReason> {
    let (state, rest) = next_word(value);
    let enabled = match state.to_ascii_uppercase().as_str() {
        "ON" => true,
        "OFF" => false,
        _ => return Err(SkipReason::Malformed),
    };
    let (kind_text, params) = next_word(rest);
    let kind_upper = kind_text.to_ascii_uppercase();
    let kind = match kind_upper.as_str() {
        "PK" | "PEQ" | "MODAL" => FilterKind::Pk,
        "LSC" => FilterKind::Lsc,
        "HSC" => FilterKind::Hsc,
        "LP" | "LPQ" => FilterKind::Lp,
        "HP" | "HPQ" => FilterKind::Hp,
        "NONE" => return Ok(Line::Nothing),
        "LS" | "HS" => return Err(SkipReason::CornerShelf),
        "" => return Err(SkipReason::Malformed),
        _ => return Err(SkipReason::UnsupportedType(kind_text.to_owned())),
    };
    if after_keyword(params, "BW").next().is_some() {
        return Err(SkipReason::BandwidthOct);
    }
    let is_shelf = matches!(kind, FilterKind::Lsc | FilterKind::Hsc);
    // `LSC 12 dB Fc …`: a number right after the type is the slope.
    if is_shelf && !split_number(params, false).0.is_empty() {
        return Err(SkipReason::ShelfSlope);
    }

    let fc = read_number(params, Field::Fc)?;
    let gain_db = if kind.has_gain() {
        read_number(params, Field::Gain)?
    } else {
        0.0
    };
    let q = match read_number(params, Field::Q) {
        Err(SkipReason::Missing(_)) if is_shelf => return Err(SkipReason::ShelfWithoutQ),
        Err(SkipReason::Missing(_)) if !kind.has_gain() => DEFAULT_PASS_Q,
        other => other?,
    };
    let filter = Filter {
        enabled,
        kind,
        fc,
        gain_db,
        q,
    };
    filter.check()?;
    Ok(Line::Filter(filter))
}

/// Finds and reads a value of a filter. Like APO, this ignores any other text on the line
/// (`T60 target` of `Modal` filters, for example).
fn read_number(params: &str, field: Field) -> Result<f64, SkipReason> {
    let (keyword, unit) = match field {
        Field::Fc => ("Fc", "Hz"),
        Field::Gain => ("Gain", "dB"),
        Field::Q => ("Q", ""),
        // Not a filter value, see `parse_preamp`.
        Field::Preamp => return Err(SkipReason::Missing(field)),
    };
    let number = after_keyword(params, keyword)
        .map(|rest| split_number(rest, field == Field::Fc))
        .find(|(number, rest)| {
            !number.is_empty() && strip_prefix_ignore_case(rest.trim_start(), unit).is_some()
        })
        .map(|(number, _)| number)
        .ok_or(SkipReason::Missing(field))?;
    to_number(number, field)
}

fn to_number(text: &str, field: Field) -> Result<f64, SkipReason> {
    let number: String = text
        .chars()
        .filter(|&c| !is_no_break_space(c))
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let value: f64 = number.parse().map_err(|_| SkipReason::BadNumber(field))?;
    // APO takes a dot before the last three digits as a thousands separator.
    let thousands =
        field == Field::Fc && number.len() >= 5 && number.as_bytes()[number.len() - 4] == b'.';
    Ok(if thousands { value * 1000.0 } else { value })
}

/// The text after each place where `keyword` starts a word.
fn after_keyword<'a>(text: &'a str, keyword: &'a str) -> impl Iterator<Item = &'a str> {
    let mut previous = ' ';
    text.char_indices().filter_map(move |(i, c)| {
        let word_start = previous.is_whitespace();
        previous = c;
        if word_start {
            strip_prefix_ignore_case(&text[i..], keyword)
        } else {
            None
        }
    })
}

/// Splits a number off the start, after any spaces. It is not yet checked to be valid.
fn split_number(text: &str, allow_no_break_space: bool) -> (&str, &str) {
    let text = text.trim_start();
    let end = text
        .find(|c: char| {
            !(c.is_ascii_digit()
                || matches!(c, '+' | '-' | '.' | ',' | 'e' | 'E')
                || allow_no_break_space && is_no_break_space(c))
        })
        .unwrap_or(text.len());
    text.split_at(end)
}

fn is_no_break_space(c: char) -> bool {
    matches!(c, '\u{a0}' | '\u{202f}')
}

fn next_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_at(text.find(char::is_whitespace).unwrap_or(text.len()))
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(kind: FilterKind, fc: f64, gain_db: f64, q: f64) -> Filter {
        Filter {
            enabled: true,
            kind,
            fc,
            gain_db,
            q,
        }
    }

    fn profile(preamp_db: f64, filters: Vec<Filter>) -> EqProfile {
        EqProfile {
            id: "1".into(),
            name: "Test".into(),
            preamp_db,
            auto_preamp: false,
            filters,
        }
    }

    /// Parses one line that must give one filter.
    fn one(line: &str) -> Filter {
        let parsed = parse(line);
        assert_eq!(parsed.skipped, [], "{line}");
        assert_eq!(parsed.filters.len(), 1, "{line}");
        parsed.filters[0]
    }

    #[test]
    fn writes_apo_text() {
        let mut off = filter(FilterKind::Hsc, 10000.0, -4.25, 0.7);
        off.enabled = false;
        let text = write(&profile(
            -6.3,
            vec![
                filter(FilterKind::Pk, 105.0, 3.0, 0.71),
                filter(FilterKind::Lsc, 62.54, -0.001, 1.0),
                off,
                filter(FilterKind::Lp, 18000.0, 5.0, FRAC_1_SQRT_2),
                filter(FilterKind::Hp, 20.125, 0.0, 10.0),
            ],
        ));
        assert_eq!(
            text.unwrap(),
            "Preamp: -6.3 dB\n\
             Filter 1: ON PK Fc 105 Hz Gain 3.0 dB Q 0.71\n\
             Filter 2: ON LSC Fc 62.5 Hz Gain 0.0 dB Q 1\n\
             Filter 3: OFF HSC Fc 10000 Hz Gain -4.25 dB Q 0.7\n\
             Filter 4: ON LPQ Fc 18000 Hz Q 0.707\n\
             Filter 5: ON HPQ Fc 20.1 Hz Q 10\n"
        );
    }

    #[test]
    fn writes_the_auto_preamp() {
        let mut profile = profile(0.0, vec![filter(FilterKind::Pk, 1000.0, 6.0, 1.41)]);
        profile.auto_preamp = true;
        assert!(write(&profile).unwrap().starts_with("Preamp: -6.0 dB\n"));
    }

    #[test]
    fn does_not_write_bad_values() {
        let bad = filter(FilterKind::Pk, f64::NAN, 0.0, 1.0);
        assert_eq!(write(&profile(0.0, vec![bad])), Err(OutOfRange(Field::Fc)));
    }

    #[test]
    fn limits_the_manual_preamp() {
        for (preamp, text) in [(-60.0, "Preamp: -60.0 dB\n"), (12.0, "Preamp: 12.0 dB\n")] {
            assert_eq!(write(&profile(preamp, vec![])).unwrap(), text);
            let parsed = parse(text);
            assert_eq!(parsed.preamp_db, Some(preamp));
            assert_eq!(parsed.skipped, []);
        }
        for preamp in [-60.01, 12.01, f64::NAN, f64::INFINITY] {
            assert_eq!(
                write(&profile(preamp, vec![])),
                Err(OutOfRange(Field::Preamp))
            );
        }
    }

    #[test]
    fn does_not_limit_the_auto_preamp() {
        let boost = filter(FilterKind::Pk, 1000.0, 30.0, 1.0);
        let mut profile = profile(0.0, vec![boost; 3]);
        profile.auto_preamp = true;
        assert!(write(&profile).unwrap().starts_with("Preamp: -90.0 dB\n"));
    }

    #[test]
    fn write_parse_write_is_stable() {
        let kinds = [
            FilterKind::Pk,
            FilterKind::Lsc,
            FilterKind::Hsc,
            FilterKind::Lp,
            FilterKind::Hp,
        ];
        let mut filters = vec![
            filter(FilterKind::Pk, 10.0, -30.0, 0.1),
            filter(FilterKind::Pk, 20000.0, 30.0, 100.0),
            filter(FilterKind::Pk, 19999.96, 29.999, 99.9996),
        ];
        for i in 0..2000 {
            let x = f64::from(i);
            let mut f = filter(
                kinds[i as usize % kinds.len()],
                10.0 + x * 9.87654,
                -30.0 + x * 0.029987,
                0.1 + x * 0.049321,
            );
            f.enabled = i % 3 != 0;
            filters.push(f);
        }
        let first = write(&profile(-6.345, filters.clone())).unwrap();
        let parsed = parse(&first);
        assert_eq!(parsed.skipped, []);
        assert_eq!(parsed.filters.len(), filters.len());
        for (before, after) in filters.iter().zip(&parsed.filters) {
            assert_eq!((before.enabled, before.kind), (after.enabled, after.kind));
            assert!((before.fc - after.fc).abs() < 0.051, "{before:?} {after:?}");
        }
        assert_eq!(
            write(&profile(parsed.preamp_db.unwrap(), parsed.filters)).unwrap(),
            first
        );
    }

    #[test]
    fn bypass_text_is_only_a_zero_preamp() {
        assert_eq!(BYPASS_TEXT.trim_end(), "Preamp: 0 dB");
        let zero = ParsedEq {
            preamp_db: Some(0.0),
            ..ParsedEq::default()
        };
        assert_eq!(parse(BYPASS_TEXT), zero);
    }

    #[test]
    fn reads_an_autoeq_file() {
        let parsed = parse(
            "Preamp: -6.2 dB\n\
             Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\n\
             Filter 2: ON PK Fc 183 Hz Gain -3.1 dB Q 0.54\n\
             Filter 3: ON PK Fc 1245 Hz Gain 1.8 dB Q 1.64\n\
             Filter 4: ON PK Fc 2411 Hz Gain -2.4 dB Q 2.51\n\
             Filter 5: ON PK Fc 3310 Hz Gain 4.0 dB Q 3.02\n\
             Filter 6: ON PK Fc 4822 Hz Gain -1.7 dB Q 4.77\n\
             Filter 7: ON PK Fc 5903 Hz Gain 2.9 dB Q 5.12\n\
             Filter 8: ON PK Fc 7450 Hz Gain -4.6 dB Q 2.20\n\
             Filter 9: ON PK Fc 8991 Hz Gain 0.6 dB Q 6.00\n\
             Filter 10: ON HSC Fc 10000 Hz Gain -1.3 dB Q 0.70\n",
        );
        assert_eq!(parsed.preamp_db, Some(-6.2));
        assert_eq!(parsed.skipped, []);
        assert_eq!(parsed.filters.len(), 10);
        assert_eq!(parsed.filters[0], filter(FilterKind::Lsc, 105.0, 5.5, 0.7));
        assert_eq!(
            parsed.filters[5],
            filter(FilterKind::Pk, 4822.0, -1.7, 4.77)
        );
        assert_eq!(
            parsed.filters[9],
            filter(FilterKind::Hsc, 10000.0, -1.3, 0.7)
        );
    }

    #[test]
    fn reads_all_supported_types() {
        for (name, kind) in [
            ("PK", FilterKind::Pk),
            ("PEQ", FilterKind::Pk),
            ("Modal", FilterKind::Pk),
            ("LSC", FilterKind::Lsc),
            ("HSC", FilterKind::Hsc),
        ] {
            let line = format!("Filter 1: ON {name} Fc 100 Hz Gain 2 dB Q 1.5");
            assert_eq!(one(&line), filter(kind, 100.0, 2.0, 1.5));
        }
        for (name, kind) in [
            ("LP", FilterKind::Lp),
            ("LPQ", FilterKind::Lp),
            ("HP", FilterKind::Hp),
            ("HPQ", FilterKind::Hp),
        ] {
            let line = format!("Filter 1: ON {name} Fc 100 Hz");
            assert_eq!(one(&line), filter(kind, 100.0, 0.0, FRAC_1_SQRT_2));
            let line = format!("{line} Q 1.5");
            assert_eq!(one(&line), filter(kind, 100.0, 0.0, 1.5));
        }
    }

    #[test]
    fn accepts_loose_formatting() {
        let expected = filter(FilterKind::Pk, 1250.0, -3.5, 1.41);
        for line in [
            "Filter: ON PK Fc 1250 Hz Gain -3.5 dB Q 1.41",
            "\t Filter  12 :\tON   PK\tFc  1250  Hz   Gain  -3.5  dB\tQ  1.41  ",
            "filter 1: on pk fc 1250hz gain -3.5db q1.41",
            "Filter 1: ON PK Fc 1250,0 Hz Gain -3,5 dB Q 1,41",
            "Filter 1: ON PK Fc 1\u{a0}250 Hz Gain -3.5 dB Q 1.41",
            "Filter 1: ON PK Fc 1\u{202f}250\u{a0}Hz Gain -3.5 dB Q 1.41",
            "Filter 1: ON Modal Fc 1250 Hz Gain -3.5 dB Q 1.41 T60 target 300 ms",
        ] {
            assert_eq!(one(line), expected, "{line}");
        }
        assert!(!one("Filter 1: OFF PK Fc 1250 Hz Gain 1 dB Q 1").enabled);
    }

    #[test]
    fn reads_crlf_with_bom_comments_and_blank_lines() {
        let parsed = parse(
            "\u{feff}Preamp: -6,5 dB\r\n\r\n# Filter 9: comment\r\n   \r\n\
             Filter 1: ON PK Fc 100 Hz Gain 1.0 dB Q 1\r\nInclude: other.txt\r\n",
        );
        assert_eq!(parsed.preamp_db, Some(-6.5));
        assert_eq!(parsed.filters, [filter(FilterKind::Pk, 100.0, 1.0, 1.0)]);
        assert_eq!(
            parsed.skipped,
            [SkippedLine {
                line: 6,
                text: "Include: other.txt".into(),
                reason: SkipReason::UnsupportedCommand("Include".into()),
            }]
        );
    }

    #[test]
    fn several_preamps_add_up() {
        let parsed = parse("Preamp: -6 dB\nPreamp: 1.5 dB\n");
        assert_eq!(parsed.preamp_db, Some(-4.5));
    }

    #[test]
    fn skips_a_preamp_that_takes_the_sum_over_a_limit() {
        for (first, second) in [(8.0, 5.0), (-40.0, -21.0)] {
            let parsed = parse(&format!(
                "Preamp: {first} dB\nPreamp: {second} dB\nPreamp: -1 dB"
            ));
            assert_eq!(parsed.preamp_db, Some(first - 1.0));
            assert_eq!(parsed.skipped.len(), 1);
            assert_eq!(parsed.skipped[0].line, 2);
            assert_eq!(
                parsed.skipped[0].reason,
                SkipReason::OutOfRange(OutOfRange(Field::Preamp))
            );
        }
    }

    #[test]
    fn applies_the_thousands_rule() {
        for (text, fc) in [
            ("1.000", 1000.0),
            ("1,000", 1000.0),
            ("12.500", 12500.0),
            ("20.125", 20125.0),
            ("20.12", 20.12),
            ("100.5", 100.5),
            ("1250.0", 1250.0),
        ] {
            let parsed = parse(&format!("Filter 1: ON PK Fc {text} Hz Gain 1 dB Q 1.250"));
            if fc > crate::FC_MAX_HZ {
                assert_eq!(
                    parsed.skipped[0].reason,
                    SkipReason::OutOfRange(OutOfRange(Field::Fc))
                );
            } else {
                assert_eq!(parsed.filters, [filter(FilterKind::Pk, fc, 1.0, 1.25)]);
            }
        }
        // Four characters are too short for the rule: 0.125 Hz, not 125 Hz.
        assert_eq!(
            parse("Filter 1: ON PK Fc .125 Hz Gain 1 dB Q 1").filters,
            []
        );
    }

    #[test]
    fn skips_with_a_reason() {
        use SkipReason::*;
        let range = |field| OutOfRange(crate::OutOfRange(field));
        for (line, reason) in [
            ("Filter 1: ON LS Fc 100 Hz Gain 3 dB", CornerShelf),
            ("Filter 1: ON HS 6 dB Fc 100 Hz Gain 3 dB", CornerShelf),
            ("Filter 1: ON LSC 12 dB Fc 100 Hz Gain 3 dB", ShelfSlope),
            ("Filter 1: ON HSC 6dB Fc 100 Hz Gain 3 dB", ShelfSlope),
            ("Filter 1: ON LSC Fc 100 Hz Gain 3 dB", ShelfWithoutQ),
            (
                "Filter 1: ON PK Fc 100 Hz Gain 3 dB BW Oct 0.5",
                BandwidthOct,
            ),
            (
                "Filter 1: ON NO Fc 100 Hz Q 30",
                UnsupportedType("NO".into()),
            ),
            ("FilterCurve: x", UnsupportedCommand("FilterCurve".into())),
            ("Filter 1: ON PK Gain 3 dB Q 1", Missing(Field::Fc)),
            ("Filter 1: ON PK Fc 100 Gain 3 dB Q 1", Missing(Field::Fc)),
            ("Filter 1: ON PK Fc 100 Hz Q 1", Missing(Field::Gain)),
            ("Filter 1: ON PK Fc 100 Hz Gain 3 dB", Missing(Field::Q)),
            ("Preamp:", Missing(Field::Preamp)),
            (
                "Filter 1: ON PK Fc 1.2.3 Hz Gain 3 dB Q 1",
                BadNumber(Field::Fc),
            ),
            ("Preamp: --6 dB", BadNumber(Field::Preamp)),
            ("Filter 1: ON PK Fc 5 Hz Gain 3 dB Q 1", range(Field::Fc)),
            (
                "Filter 1: ON PK Fc 100 Hz Gain 31 dB Q 1",
                range(Field::Gain),
            ),
            ("Filter 1: ON LPQ Fc 100 Hz Q 0", range(Field::Q)),
            ("Preamp: - 6 dB", BadNumber(Field::Preamp)),
            ("Preamp: 1 250 dB", BadNumber(Field::Preamp)),
            ("Preamp: about -6 dB", BadNumber(Field::Preamp)),
            ("Preamp: -6", BadNumber(Field::Preamp)),
            ("Preamp: 1e999 dB", range(Field::Preamp)),
            ("Preamp: -60.1 dB", range(Field::Preamp)),
            ("Preamp: 13.1 dB", range(Field::Preamp)),
            ("Filter 1: PK Fc 100 Hz Gain 3 dB Q 1", Malformed),
            ("Filter 1: ON", Malformed),
            ("some text", Malformed),
        ] {
            let parsed = parse(&format!("\n{line}\nPreamp: -1 dB"));
            assert_eq!(parsed.filters, [], "{line}");
            assert_eq!(parsed.preamp_db, Some(-1.0), "{line}");
            assert_eq!(
                parsed.skipped,
                [SkippedLine {
                    line: 2,
                    text: line.into(),
                    reason,
                }]
            );
        }
    }

    #[test]
    fn a_missing_preamp_is_not_a_preamp_of_zero() {
        let line = "Filter 1: ON PK Fc 100 Hz Gain 1 dB Q 1";
        assert_eq!(parse(line).preamp_db, None);
        assert_eq!(parse(&format!("Preamp: 0 dB\n{line}")).preamp_db, Some(0.0));
        // Out of range, so it is skipped.
        assert_eq!(parse(&format!("Preamp: -61 dB\n{line}")).preamp_db, None);
    }

    /// The numbers and reasons of the skipped lines.
    fn skipped(parsed: &ParsedEq) -> Vec<(usize, SkipReason)> {
        let skipped = parsed.skipped.iter();
        skipped.map(|s| (s.line, s.reason.clone())).collect()
    }

    #[test]
    fn lines_for_all_devices_and_channels_are_used() {
        let parsed = parse(
            "Device: all\nChannel: all\nPreamp: -3 dB\nchannel : ALL \n\
             Filter 1: ON PK Fc 100 Hz Gain 1 dB Q 1",
        );
        assert_eq!(parsed.preamp_db, Some(-3.0));
        assert_eq!(parsed.filters.len(), 1);
        assert_eq!(parsed.skipped, []);
    }

    #[test]
    fn lines_for_some_channels_or_devices_are_skipped() {
        use SkipReason::*;
        for (command, value, reason) in [
            ("Channel", "L", SomeChannels),
            ("Channel", "L R", SomeChannels),
            ("Channel", "", SomeChannels),
            ("Device", "Headphones; Speakers", SomeDevices),
        ] {
            let parsed = parse(&format!(
                "Filter 1: ON PK Fc 100 Hz Gain 1 dB Q 1\n\
                 {command}: {value}\n\
                 Preamp: -6 dB\n\
                 Filter 2: ON PK Fc 200 Hz Gain 1 dB Q 1\n\
                 Filter 3: ON LS Fc 200 Hz Gain 1 dB\n\
                 Filter 4: ON None\n\
                 Include: x.txt\n\
                 {command}: all\n\
                 Preamp: -1 dB\n\
                 Filter 5: ON PK Fc 300 Hz Gain 1 dB Q 1"
            ));
            assert_eq!(parsed.preamp_db, Some(-1.0));
            let fcs: Vec<_> = parsed.filters.iter().map(|f| f.fc).collect();
            assert_eq!(fcs, [100.0, 300.0]);
            assert_eq!(
                skipped(&parsed),
                [
                    (3, reason.clone()),
                    (4, reason.clone()),
                    (5, reason),
                    (7, UnsupportedCommand("Include".into())),
                ]
            );
        }
    }

    #[test]
    fn devices_and_channels_are_limited_separately() {
        use SkipReason::*;
        let parsed = parse(
            "Device: Headphones\nChannel: L\nPreamp: -1 dB\nDevice: all\nPreamp: -2 dB\n\
             Channel: all\nPreamp: -4 dB",
        );
        assert_eq!(parsed.preamp_db, Some(-4.0));
        assert_eq!(skipped(&parsed), [(3, SomeDevices), (5, SomeChannels)]);
    }

    #[test]
    fn lines_under_a_condition_are_skipped() {
        use SkipReason::*;
        let parsed = parse(
            "Preamp: -1 dB\n\
             If: a == 1\n\
             Preamp: -2 dB\n\
             if : b == 1\n\
             Filter 1: ON PK Fc 100 Hz Gain 1 dB Q 1\n\
             EndIf:\n\
             Filter 2: ON LS Fc 200 Hz Gain 1 dB\n\
             ElseIf: c == 1\n\
             Filter 3: ON None\n\
             Include: x.txt\n\
             Else:\n\
             Channel: all\n\
             Preamp: -4 dB\n\
             ENDIF:\n\
             Filter 4: ON PK Fc 300 Hz Gain 1 dB Q 1",
        );
        assert_eq!(parsed.preamp_db, Some(-1.0));
        assert_eq!(parsed.filters, [filter(FilterKind::Pk, 300.0, 1.0, 1.0)]);
        assert_eq!(
            skipped(&parsed),
            [
                (3, Conditional),
                (5, Conditional),
                (7, Conditional),
                (10, UnsupportedCommand("Include".into())),
                (13, Conditional),
            ]
        );
        assert_eq!(Conditional.to_string(), "only under a condition");
    }

    #[test]
    fn an_open_condition_lasts_and_a_lone_end_does_nothing() {
        let parsed = parse("EndIf:\nElse:\nPreamp: -1 dB\nIf: a\nIf: b\nEndIf:\nPreamp: -2 dB");
        assert_eq!(parsed.preamp_db, Some(-1.0));
        assert_eq!(skipped(&parsed), [(7, SkipReason::Conditional)]);
    }

    #[test]
    fn a_channel_that_depends_on_a_condition_limits_the_lines_after_it() {
        for (lines, limited) in [
            ("If: a\nChannel: L\nEndIf:", true),
            ("If: a\nChannel: L\nElse:\nChannel: all\nEndIf:", true),
            ("If: a\nIf: b\nChannel: L\nEndIf:\nEndIf:", true),
            // Without `a`, it is still only the left channel.
            ("Channel: L\nIf: a\nChannel: all\nEndIf:", true),
            ("If: a\nChannel: L\nChannel: all\nEndIf:", false),
            ("If: a\nChannel: L\nEndIf:\nChannel: all", false),
        ] {
            let parsed = parse(&format!("{lines}\nPreamp: -1 dB"));
            let reasons: Vec<_> = parsed.skipped.iter().map(|s| &s.reason).collect();
            let expected: &[_] = if limited {
                &[&SkipReason::SomeChannels]
            } else {
                &[]
            };
            assert_eq!(reasons, expected, "{lines}");
        }
    }

    #[test]
    fn empty_slots_are_ignored() {
        assert_eq!(
            parse("Filter 1: ON None\nFilter 2: OFF None"),
            ParsedEq::default()
        );
    }
}
