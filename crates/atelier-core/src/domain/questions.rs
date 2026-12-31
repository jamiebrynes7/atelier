use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Questions {
    pub first: String,
    pub more: usize,
}

impl Questions {
    pub(crate) fn of(asked: &[Option<&str>]) -> Option<Self> {
        let mut readable = asked.iter().flatten().map(|text| in_one_line(text));
        Some(Self {
            first: readable.find(|text| !text.is_empty())?,
            more: asked.len() - 1,
        })
    }
}

fn in_one_line(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_can_be_read_stands_for_all() {
        for (asked, expected) in [
            (&[Some("Red?")][..], Some(("Red?", 0))),
            (&[Some("Red?"), Some("Large?"), None], Some(("Red?", 2))),
            (&[None, Some(" "), Some("Large?")], Some(("Large?", 2))),
            (
                &[Some("Keep it?\n\n  It is \u{1b}old.\n")],
                Some(("Keep it? It is old.", 0)),
            ),
            (&[None, Some("\n")], None),
            (&[], None),
        ] {
            let found = Questions::of(asked);
            let found = found
                .as_ref()
                .map(|found| (found.first.as_str(), found.more));
            assert_eq!(found, expected, "{asked:?}");
        }
    }
}
