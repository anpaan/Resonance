//! The LRC format: lines of text with one or more times before them.

use crate::Line;

/// The lines, sorted by time. Lines without text are pauses. `None` if no line has a time and text.
pub(crate) fn parse(lrc: &str) -> Option<Vec<Line>> {
    let mut offset = 0;
    let mut lines = Vec::new();
    for line in lrc.trim_start_matches('\u{feff}').lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((ms, after)) = leading_time(rest) {
            times.push(ms);
            rest = after.trim_start();
        }
        if times.is_empty() {
            offset = offset_tag(rest).unwrap_or(offset);
            continue;
        }
        let text = without_word_times(rest);
        lines.extend(times.into_iter().map(|ms| Line {
            ms,
            text: text.clone(),
        }));
    }
    if lines.iter().all(|line| line.text.is_empty()) {
        return None;
    }
    // The offset can stand after the lines.
    for line in &mut lines {
        let ms = i64::from(line.ms).saturating_sub(offset).max(0);
        line.ms = u32::try_from(ms).unwrap_or(u32::MAX);
    }
    lines.sort_by_key(|line| line.ms);
    Some(lines)
}

/// `[mm:ss.xx]` at the start, and what follows it.
fn leading_time(text: &str) -> Option<(u32, &str)> {
    let (inner, after) = text.strip_prefix('[')?.split_once(']')?;
    Some((time(inner)?, after))
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx` in ms.
fn time(text: &str) -> Option<u32> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, "0"));
    let seconds = number(seconds, 2).filter(|s| *s < 60)?;
    let fraction_ms = number(fraction, 3)? * [100, 10, 1][fraction.len() - 1];
    Some((number(minutes, 4)? * 60 + seconds) * 1000 + fraction_ms)
}

/// Only digits, at least one and at most `max_digits`.
fn number(text: &str, max_digits: usize) -> Option<u32> {
    if text.len() > max_digits || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn offset_tag(line: &str) -> Option<i64> {
    let (key, value) = line.strip_prefix('[')?.strip_suffix(']')?.split_once(':')?;
    if !key.trim().eq_ignore_ascii_case("offset") {
        return None;
    }
    value.trim().parse().ok()
}

/// Removes `<mm:ss.xx>`, and the double spaces that this leaves. Other text in `<…>` stays.
fn without_word_times(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    let mut removed = false;
    while let Some(start) = rest.find('<') {
        let (before, tag) = rest.split_at(start);
        result.push_str(before);
        match tag[1..].split_once('>') {
            Some((inner, after)) if time(inner).is_some() => {
                removed = true;
                rest = after;
            }
            _ => {
                result.push('<');
                rest = &tag[1..];
            }
        }
    }
    result.push_str(rest);
    if removed {
        result = result.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(lrc: &str) -> Vec<(u32, String)> {
        parse(lrc)
            .unwrap()
            .into_iter()
            .map(|line| (line.ms, line.text))
            .collect()
    }

    fn lines(expected: &[(u32, &str)]) -> Vec<(u32, String)> {
        expected.iter().map(|(ms, t)| (*ms, (*t).into())).collect()
    }

    #[test]
    fn time_formats() {
        assert_eq!(
            parsed("[01:02]a\n[01:02.3]b\n[01:02.34] c\n[01:02.345]d\n[100:00.00]e"),
            lines(&[
                (62_000, "a"),
                (62_300, "b"),
                (62_340, "c"),
                (62_345, "d"),
                (6_000_000, "e")
            ])
        );
    }

    #[test]
    fn not_a_time() {
        for text in [
            "[00:60.00]a",
            "[00:01.2345]a",
            "[00:+1]a",
            "[:01]a",
            "[00:]a",
            "[00:01.]a",
            "[00:01",
            "[]a",
            "[99999999999:00]a",
            "[é:01]a",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn several_times_are_sorted() {
        assert_eq!(
            parsed("[00:10.00][00:30.00] again\n[00:20.00]once"),
            lines(&[(10_000, "again"), (20_000, "once"), (30_000, "again")])
        );
    }

    #[test]
    fn crlf_and_bom() {
        assert_eq!(
            parsed("\u{feff}[00:01.00]a\r\n[00:02.00]b\r\n"),
            lines(&[(1000, "a"), (2000, "b")])
        );
    }

    #[test]
    fn empty_lines_are_pauses() {
        assert_eq!(
            parsed("[00:01.00]a\n[00:02.00]\n\n[00:03.00] b"),
            lines(&[(1000, "a"), (2000, ""), (3000, "b")])
        );
    }

    #[test]
    fn tags_are_left_out_but_brackets_in_the_text_stay() {
        assert_eq!(
            parsed("[ar:x]\n[length: 03:20]\nno time\n[00:01.00][Chorus] a"),
            lines(&[(1000, "[Chorus] a")])
        );
    }

    #[test]
    fn offset() {
        let text = "[00:00.20]a\n[00:02.00]b\n";
        assert_eq!(
            parsed(&format!("[offset:+500]\n{text}")),
            lines(&[(0, "a"), (1500, "b")])
        );
        assert_eq!(
            parsed(&format!("{text}[Offset: -500]")),
            lines(&[(700, "a"), (2500, "b")])
        );
        assert_eq!(
            parsed(&format!("[offset:x]\n{text}")),
            lines(&[(200, "a"), (2000, "b")])
        );
        let extreme = format!("[offset:{}]\n{text}", i64::MIN);
        assert_eq!(parsed(&extreme)[0].0, u32::MAX);
    }

    #[test]
    fn word_times_are_removed() {
        assert_eq!(
            parsed("[00:01.00]<00:01.00> one <00:01.50> two<00:02.00>\n[00:03.00]I <3 <you>"),
            lines(&[(1000, "one two"), (3000, "I <3 <you>")])
        );
    }

    #[test]
    fn no_usable_line() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("only\ntext"), None);
        assert_eq!(parse("[ar:x]\n[00:01.00]\n[00:02.00] "), None);
    }
}
