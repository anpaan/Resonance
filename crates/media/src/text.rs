//! Artist and album clean-up (ADR-003).

/// Apple Music joins artist and album with an em dash (U+2014) and leaves the album empty.
const SEPARATOR: &str = " \u{2014} ";
const ALBUM_SUFFIXES: [&str; 2] = [" - Single", " - EP"];

/// Returns the artist and album to display for the raw SMTC values.
pub(crate) fn artist_album(raw_artist: &str, raw_album: &str) -> (String, String) {
    let (artist, album) = if raw_album.trim().is_empty() {
        raw_artist
            .rsplit_once(SEPARATOR)
            .unwrap_or((raw_artist, ""))
    } else {
        (raw_artist, raw_album)
    };
    let album = ALBUM_SUFFIXES
        .iter()
        .find_map(|suffix| album.strip_suffix(suffix))
        .unwrap_or(album);
    (artist.trim().to_owned(), album.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(raw_artist: &str, raw_album: &str, artist: &str, album: &str) {
        assert_eq!(
            artist_album(raw_artist, raw_album),
            (artist.to_owned(), album.to_owned())
        );
    }

    #[test]
    fn splits_combined_artist_and_album() {
        check("Muse — Absolution", "", "Muse", "Absolution");
    }

    #[test]
    fn keeps_artist_without_album() {
        check("Muse", "", "Muse", "");
        check("", "", "", "");
    }

    #[test]
    fn splits_at_the_last_separator() {
        check("A — B — Album", "", "A — B", "Album");
    }

    #[test]
    fn ignores_other_dashes() {
        check("Jay-Z", "", "Jay-Z", "");
        check("A - B", "", "A - B", "");
        check("A—B", "", "A—B", "");
    }

    #[test]
    fn strips_single_and_ep() {
        check("Muse — Uprising - Single", "", "Muse", "Uprising");
        check("Muse — Dead Star - EP", "", "Muse", "Dead Star");
        check("Muse", "Uprising - Single", "Muse", "Uprising");
        check("Muse — Single", "", "Muse", "Single");
    }

    #[test]
    fn leaves_a_normal_player_alone() {
        check("Muse", "Absolution", "Muse", "Absolution");
        check("A — B", "Album", "A — B", "Album");
    }
}
