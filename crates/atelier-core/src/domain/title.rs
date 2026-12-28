const SLUG_LENGTH: usize = 40;

text_type!(Title, "a title");

impl Title {
    pub(crate) fn slug(&self) -> String {
        let mut slug = String::new();
        let words = self
            .0
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty());
        for word in words {
            if slug.is_empty() {
                slug.extend(word.chars().take(SLUG_LENGTH));
            } else if slug.len() + 1 + word.len() <= SLUG_LENGTH {
                slug.push('-');
                slug.push_str(word);
            } else {
                break;
            }
        }
        slug.to_ascii_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_is_cut_at_a_whole_word() {
        let long = "x".repeat(SLUG_LENGTH + 1);
        for (title, slug) in [
            ("Dispatch a worker", "dispatch-a-worker"),
            ("  `core`: don't   retry (2x)! ", "core-don-t-retry-2x"),
            (
                "Show every stale pull request on the shared board",
                "show-every-stale-pull-request-on-the",
            ),
            ("Café menu", "caf-menu"),
            ("日本語 🎨", ""),
            (&long, &long[1..]),
        ] {
            assert_eq!(title.parse::<Title>().unwrap().slug(), slug, "{title}");
        }
    }
}
