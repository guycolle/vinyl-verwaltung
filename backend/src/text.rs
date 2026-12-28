//! Comparing and shortening text.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Lower case letters and digits without accents, words separated by one space.
///
/// `Björk – Début` becomes `bjork debut`, so different spellings compare as equal.
pub fn fold(value: &str) -> String {
    let plain: String = value
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Compares catalog numbers. `SK 026`, `SK-026` and `sk026` are the same.
pub fn fold_catalog_number(value: &str) -> String {
    fold(value).replace(' ', "")
}

/// Removes additions such as ` (2015 Remaster)` at the end.
pub fn without_suffix(title: &str) -> &str {
    title
        .trim()
        .strip_suffix([')', ']'])
        .and_then(|rest| rest.rsplit_once(['(', '[']))
        .map(|(main, _)| main.trim())
        .filter(|main| !main.is_empty())
        .unwrap_or(title.trim())
}

/// Whole sentences up to `limit` characters. Cuts at a word if the first sentence is longer.
pub fn excerpt(text: &str, limit: usize) -> String {
    let text = text.trim();
    let Some((end, _)) = text.char_indices().nth(limit) else {
        return text.to_owned();
    };
    let start = &text[..end];
    // A full stop after a single letter or a number is an abbreviation or an ordinal number.
    let sentence_end = start.rmatch_indices(['.', '!', '?']).find(|(index, _)| {
        let word = start[..*index]
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or("");
        text[index + 1..].starts_with(char::is_whitespace)
            && word.chars().count() > 1
            && !word.chars().all(|c| c.is_ascii_digit())
    });
    match sentence_end {
        Some((index, _)) => start[..=index].to_owned(),
        None => {
            let words = start
                .rsplit_once(char::is_whitespace)
                .map_or(start, |(w, _)| w);
            format!("{}…", words.trim_end())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_accents_case_and_punctuation() {
        assert_eq!(fold("Björk – Début!"), "bjork debut");
        assert_eq!(fold("  AC/DC "), "ac dc");
        assert_eq!(fold("Zürich West"), fold("ZURICH-WEST"));
        assert_eq!(fold_catalog_number("SK 026"), fold_catalog_number("sk-026"));
    }

    #[test]
    fn removes_additions_to_titles() {
        assert_eq!(without_suffix("OK Computer (Remastered)"), "OK Computer");
        assert_eq!(without_suffix("Blue Train [Mono]"), "Blue Train");
        assert_eq!(without_suffix("( )"), "( )");
        assert_eq!(
            without_suffix("(What's The Story) Morning Glory?"),
            "(What's The Story) Morning Glory?"
        );
    }

    #[test]
    fn shortens_to_whole_sentences() {
        assert_eq!(excerpt("Kurz.", 100), "Kurz.");
        assert_eq!(excerpt("Erster Satz. Zweiter Satz.", 20), "Erster Satz.");
        assert_eq!(
            excerpt("Am 3. Mai 1997 erschien das Album. Danach kam mehr.", 45),
            "Am 3. Mai 1997 erschien das Album."
        );
        assert_eq!(
            excerpt("Am 3. Mai 1997 erschien das Album", 20),
            "Am 3. Mai 1997…"
        );
        assert_eq!(excerpt("äöü äöü", 5), "äöü…");
    }
}
