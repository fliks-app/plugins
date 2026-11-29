//! Alternative titles of a movie or series.

/// `candidates` trimmed, without blanks, case-insensitive repeats or any of `known`, first seen kept.
pub fn alternative_titles<'a>(
    known: &[&str],
    candidates: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut seen: Vec<String> = known.iter().map(|k| k.trim().to_lowercase()).collect();
    let mut out = vec![];
    for t in candidates.into_iter().map(str::trim) {
        let key = t.to_lowercase();
        if t.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(t.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_titles_blanks_and_repeats_are_dropped() {
        let got = alternative_titles(
            &["Sample Show", ""],
            [" sample show ", "", "Alt", "ALT", "Other"],
        );
        assert_eq!(got, ["Alt", "Other"]);
    }
}
