//! Finding entries by name.

use std::cmp::Reverse;

use nucleo_matcher::{
    chars,
    pattern::{Atom, AtomKind, CaseMatching, Normalization},
    Config, Matcher, Utf32String,
};

use crate::index::Entry;

const MAX_RESULTS: usize = 50;
/// Longer than any name; keeps a pasted text from taking long.
const MAX_QUERY_CHARS: usize = 100;

/// The entries of an index, prepared for searching.
pub(crate) struct Entries(Vec<Item>);

struct Item {
    entry: Entry,
    name_chars: usize,
    /// The words of the name without spaces.
    joined_name: String,
    source_order: (u8, String),
    /// Of name, source and rig.
    words: Vec<String>,
    /// The same words with spaces, for the matcher.
    text: Utf32String,
}

/// Best first.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    ExactName,
    NameStart,
    AllWords,
    Score(Reverse<u32>),
}

impl Entries {
    pub(crate) fn new(entries: Vec<Entry>) -> Self {
        Self(entries.into_iter().map(Item::new).collect())
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn find(&self, path: &str) -> Option<&Entry> {
        self.0.iter().map(|i| &i.entry).find(|e| e.path == path)
    }

    /// At most 50 entries, best first. Every word of the query must match.
    pub(crate) fn search(&self, query: &str) -> Vec<Entry> {
        let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let words = split_words(&query);
        if words.is_empty() {
            return Vec::new();
        }
        let joined = words.concat();
        let atoms: Vec<Atom> = words
            .iter()
            .map(|word| {
                let (case, normalization) = (CaseMatching::Ignore, Normalization::Never);
                Atom::new(word, case, normalization, AtomKind::Fuzzy, false)
            })
            .collect();
        let mut matcher = Matcher::new(Config::DEFAULT);

        let mut found: Vec<(Rank, &Item)> = self
            .0
            .iter()
            .filter_map(|item| Some((item.rank(&joined, &words, &atoms, &mut matcher)?, item)))
            .collect();
        found.sort_by(|(rank_a, a), (rank_b, b)| {
            // The name before the source keeps the results of one headphone together.
            rank_a
                .cmp(rank_b)
                .then_with(|| a.name_chars.cmp(&b.name_chars))
                .then_with(|| a.joined_name.cmp(&b.joined_name))
                .then_with(|| a.source_order.cmp(&b.source_order))
                .then_with(|| a.entry.path.cmp(&b.entry.path))
        });
        found.truncate(MAX_RESULTS);
        found.into_iter().map(|(_, i)| i.entry.clone()).collect()
    }
}

impl Item {
    fn new(entry: Entry) -> Self {
        let mut words = split_words(&entry.name);
        let joined_name = words.concat();
        words.extend(split_words(&entry.source));
        words.extend(split_words(entry.rig.as_deref().unwrap_or_default()));
        Self {
            name_chars: entry.name.chars().count(),
            joined_name,
            source_order: source_order(&entry.source),
            text: words.join(" ").into(),
            words,
            entry,
        }
    }

    fn rank(
        &self,
        joined: &str,
        words: &[String],
        atoms: &[Atom],
        matcher: &mut Matcher,
    ) -> Option<Rank> {
        if self.joined_name == joined {
            return Some(Rank::ExactName);
        }
        if self.joined_name.starts_with(joined) {
            return Some(Rank::NameStart);
        }
        if words.iter().all(|word| self.words.contains(word)) {
            return Some(Rank::AllWords);
        }
        let mut score = 0;
        for atom in atoms {
            score += u32::from(atom.score(self.text.slice(..), matcher)?);
        }
        Some(Rank::Score(Reverse(score)))
    }
}

/// For results that differ only in the source. AutoEQ's own list of recommended results takes
/// oratory1990 almost always when it has a choice, and crinacle most often after that.
fn source_order(source: &str) -> (u8, String) {
    let source = source.to_lowercase();
    let group = match source.as_str() {
        "oratory1990" => 0,
        "crinacle" => 1,
        _ => 2,
    };
    (group, source)
}

/// Lower-case words without accents. Letters and digits are separate words, so that "HD600" and
/// "HD 600" are the same, and "oratory" is a word of "oratory1990".
fn split_words(text: &str) -> Vec<String> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Letter,
        Digit,
        Other,
    }
    let mut words: Vec<String> = Vec::new();
    let mut last = Kind::Other;
    for c in text.chars() {
        // An accent written as its own character belongs to the letter before it.
        if ('\u{300}'..='\u{36f}').contains(&c) {
            continue;
        }
        let c = chars::to_lower_case(chars::normalize(c));
        let kind = if c.is_numeric() {
            Kind::Digit
        } else if c.is_alphabetic() {
            Kind::Letter
        } else {
            Kind::Other
        };
        if kind != Kind::Other {
            match words.last_mut() {
                Some(word) if kind == last => word.push(c),
                _ => words.push(c.into()),
            }
        }
        last = kind;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index;

    /// Real lines of the index.
    const LINES: &str = "\
- [1MORE Aero (ANC Off)](./HypetheSonics/GRAS%20RA0045%20in-ear/1MORE%20Aero%20(ANC%20Off)) by HypetheSonics on GRAS RA0045
- [AüR Audio Aure](./Kazi/in-ear/A%C3%BCR%20Audio%20Aure) by Kazi
- [HIFIMAN HE400se](./oratory1990/over-ear/HIFIMAN%20HE400se) by oratory1990
- [HIFIMAN HE400se](./crinacle/GRAS%2043AG-7%20over-ear/HIFIMAN%20HE400se) by crinacle on GRAS 43AG-7
- [HIFIMAN HE400se (stealth magnet)](./Filk/over-ear/HIFIMAN%20HE400se%20(stealth%20magnet)) by Filk
- [Moondrop Aria](./oratory1990/in-ear/Moondrop%20Aria) by oratory1990
- [Moondrop Aria](./Super%20Review/in-ear/Moondrop%20Aria) by Super Review
- [Moondrop Aria](./crinacle/Bruel%20&%20Kjaer%204620%20in-ear/Moondrop%20Aria) by crinacle on Bruel & Kjaer 4620
- [Moondrop Aria (2021)](./crinacle/711%20in-ear/Moondrop%20Aria%20(2021)) by crinacle on 711
- [Moondrop Aria 2](./Super%20Review/in-ear/Moondrop%20Aria%202) by Super Review
- [Moondrop Aria Snow Edition](./crinacle/711%20in-ear/Moondrop%20Aria%20Snow%20Edition) by crinacle on 711
- [Moondrop Blessing 2](./oratory1990/in-ear/Moondrop%20Blessing%202) by oratory1990
- [Moondrop Blessing 2](./crinacle/711%20in-ear/Moondrop%20Blessing%202) by crinacle on 711
- [Sennheiser HD 600 (2020)](./Kuulokenurkka/over-ear/Sennheiser%20HD%20600%20(2020)) by Kuulokenurkka
- [Sennheiser HD 600](./oratory1990/over-ear/Sennheiser%20HD%20600) by oratory1990
- [Sennheiser HD 600](./crinacle/GRAS%2043AG-7%20over-ear/Sennheiser%20HD%20600) by crinacle on GRAS 43AG-7
- [Sennheiser HD 600](./Filk/over-ear/Sennheiser%20HD%20600) by Filk
- [Sennheiser HD 650](./oratory1990/over-ear/Sennheiser%20HD%20650) by oratory1990
- [Sennheiser HD 660 S](./oratory1990/over-ear/Sennheiser%20HD%20660%20S) by oratory1990
- [Sennheiser HD 660S2](./oratory1990/over-ear/Sennheiser%20HD%20660S2) by oratory1990
- [Sennheiser HD 6XX](./oratory1990/over-ear/Sennheiser%20HD%206XX) by oratory1990
- [Sennheiser HD600 (2020)](./crinacle/GRAS%2043AG-7%20over-ear/Sennheiser%20HD600%20(2020)) by crinacle on GRAS 43AG-7
- [Sennheiser Momentum](./Innerfidelity/over-ear/Sennheiser%20Momentum) by Innerfidelity
- [Sennheiser Momentum 4 Wireless](./oratory1990/over-ear/Sennheiser%20Momentum%204%20Wireless) by oratory1990
- [Sennheiser MOMENTUM True Wireless 4](./oratory1990/in-ear/Sennheiser%20MOMENTUM%20True%20Wireless%204) by oratory1990
- [Sony WH-1000XM4](./oratory1990/over-ear/Sony%20WH-1000XM4) by oratory1990
- [Sony WH-1000XM4](./Rtings/Bruel%20&%20Kjaer%205128%20over-ear/Sony%20WH-1000XM4) by Rtings on Bruel & Kjaer 5128
- [Sony WH-1000XM4 (ANC on)](./HypetheSonics/over-ear/Sony%20WH-1000XM4%20(ANC%20on)) by HypetheSonics
- [Superlux HD 660](./oratory1990/over-ear/Superlux%20HD%20660) by oratory1990
- [Superlux HD 660 Pro 150 Ohm](./oratory1990/over-ear/Superlux%20HD%20660%20Pro%20150%20Ohm) by oratory1990
";

    fn entries() -> Entries {
        let (entries, unreadable) = index::parse(LINES);
        assert_eq!((entries.len(), unreadable), (30, 0));
        Entries::new(entries)
    }

    /// "name | source" of the results.
    fn search(query: &str) -> Vec<String> {
        let found = entries().search(query);
        found
            .iter()
            .map(|e| format!("{} | {}", e.name, e.source))
            .collect()
    }

    #[test]
    fn splits_words() {
        assert_eq!(
            split_words("Sony WH-1000XM4"),
            ["sony", "wh", "1000", "xm", "4"]
        );
        assert_eq!(split_words("AüR"), ["aur"]);
        assert_eq!(split_words("Au\u{308}R\u{200b}"), ["aur"]);
        assert!(split_words(" -() ").is_empty());
    }

    #[test]
    fn the_spelling_of_the_model_does_not_matter() {
        for query in ["hd 600", "hd600", "HD-600", " Hd  600 "] {
            assert_eq!(
                search(query)[..5],
                [
                    "Sennheiser HD 600 | oratory1990",
                    "Sennheiser HD 600 | crinacle",
                    "Sennheiser HD 600 | Filk",
                    "Sennheiser HD600 (2020) | crinacle",
                    "Sennheiser HD 600 (2020) | Kuulokenurkka",
                ],
                "{query}"
            );
        }
        assert_eq!(search("wh1000xm4")[0], "Sony WH-1000XM4 | oratory1990");
        assert_eq!(search("aur audio")[0], "AüR Audio Aure | Kazi");
    }

    #[test]
    fn the_order_of_the_sources() {
        let sources = ["Zed", "crinacle", "alpha", "Rtings", "Beta", "oratory1990"];
        let lines: String = sources
            .iter()
            .map(|s| format!("- [A 1](./{s}/A) by {s}\n"))
            .collect();
        let found = Entries::new(index::parse(&lines).0).search("a1");
        let found: Vec<_> = found.iter().map(|e| e.source.as_str()).collect();
        assert_eq!(
            found,
            ["oratory1990", "crinacle", "alpha", "Beta", "Rtings", "Zed"]
        );
    }

    #[test]
    fn source_and_rig_are_extra_words() {
        assert_eq!(
            search("hd 600 oratory")[0],
            "Sennheiser HD 600 | oratory1990"
        );
        assert_eq!(search("crinacle hd600")[0], "Sennheiser HD 600 | crinacle");
        assert_eq!(search("aria 4620"), ["Moondrop Aria | crinacle"]);
    }

    #[test]
    fn exact_name_then_start_then_words() {
        assert_eq!(
            search("moondrop aria"),
            [
                "Moondrop Aria | oratory1990",
                "Moondrop Aria | crinacle",
                "Moondrop Aria | Super Review",
                "Moondrop Aria 2 | Super Review",
                "Moondrop Aria (2021) | crinacle",
                "Moondrop Aria Snow Edition | crinacle",
            ]
        );
        // The start of a longer name comes before a shorter name with the words elsewhere.
        assert_eq!(
            search("sennheiser momentum 4"),
            [
                "Sennheiser Momentum 4 Wireless | oratory1990",
                "Sennheiser MOMENTUM True Wireless 4 | oratory1990",
            ]
        );
        assert!(Rank::NameStart < Rank::AllWords);
        assert!(Rank::AllWords < Rank::Score(Reverse(u32::MAX)));
        assert!(Rank::Score(Reverse(2)) < Rank::Score(Reverse(1)));
    }

    #[test]
    fn parts_of_words_and_missing_letters_still_match() {
        assert_eq!(search("bless")[0], "Moondrop Blessing 2 | oratory1990");
        assert_eq!(search("senheiser 650"), ["Sennheiser HD 650 | oratory1990"]);
    }

    #[test]
    fn nothing_to_find() {
        for query in ["", "  ", "()", "zzz"] {
            assert!(search(query).is_empty(), "{query:?}");
        }
    }

    #[test]
    fn at_most_50_results() {
        let (entry, _) = index::parse("- [A 1](./s/A) by S");
        let all = Entries::new(vec![entry[0].clone(); 60]);
        assert_eq!(all.search("a").len(), 50);
        assert_eq!(all.search(&"a ".repeat(100_000)).len(), 50);
    }
}
