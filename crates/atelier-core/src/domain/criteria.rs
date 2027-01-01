use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const PREFIX: char = 'c';

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Unchecked")]
pub struct Criteria {
    next: u32,
    items: Vec<Criterion>,
}

impl Criteria {
    pub fn items(&self) -> &[Criterion] {
        &self.items
    }

    pub(crate) fn all(&self) -> Selection {
        Selection {
            criteria: self.items.clone(),
            is_chosen: false,
        }
    }

    pub(crate) fn choose(&self, ids: &BTreeSet<Id>) -> Result<Selection, Unknown> {
        for id in ids {
            self.position(*id)?;
        }
        Ok(self.chosen(ids))
    }

    pub(crate) fn still_among(&self, earlier: &[Criterion]) -> Selection {
        self.chosen(&earlier.iter().map(|criterion| criterion.id).collect())
    }

    fn chosen(&self, ids: &BTreeSet<Id>) -> Selection {
        let items = self.items.iter();
        Selection {
            criteria: items
                .filter(|item| ids.contains(&item.id))
                .cloned()
                .collect(),
            is_chosen: true,
        }
    }

    pub(crate) fn add(&mut self, text: Text) -> Id {
        let id = Id(self.next);
        self.next += 1;
        self.items.push(Criterion { id, text });
        id
    }

    pub(crate) fn reword(&mut self, id: Id, text: Text) -> Result<(), Unknown> {
        let index = self.position(id)?;
        self.items[index].text = text;
        Ok(())
    }

    pub(crate) fn remove(&mut self, id: Id) -> Result<(), Unknown> {
        let index = self.position(id)?;
        self.items.remove(index);
        Ok(())
    }

    fn position(&self, id: Id) -> Result<usize, Unknown> {
        self.items
            .iter()
            .position(|criterion| criterion.id == id)
            .ok_or(Unknown(id))
    }
}

impl Default for Criteria {
    fn default() -> Self {
        Self {
            next: 1,
            items: Vec::new(),
        }
    }
}

impl TryFrom<Unchecked> for Criteria {
    type Error = Inconsistent;

    fn try_from(criteria: Unchecked) -> Result<Self, Self::Error> {
        let Unchecked { next, items } = criteria;
        let mut seen = BTreeSet::new();
        for Criterion { id, .. } in &items {
            if !seen.insert(*id) {
                return Err(Inconsistent::Duplicate(*id));
            }
            if id.0 >= next {
                return Err(Inconsistent::NextTooLow(*id));
            }
        }
        Ok(Self { next, items })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: Id,
    pub text: Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) criteria: Vec<Criterion>,
    pub(crate) is_chosen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(u32);

impl FromStr for Id {
    type Err = InvalidId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.strip_prefix(PREFIX)
            .and_then(|number| number.parse().ok())
            .map(Self)
            .filter(|id| id.0 > 0 && id.to_string() == text)
            .ok_or_else(|| InvalidId(text.to_owned()))
    }
}

impl TryFrom<String> for Id {
    type Error = InvalidId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.to_string()
    }
}

impl Display for Id {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{PREFIX}{}", self.0))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a criterion id, which looks like `c1`")]
pub struct InvalidId(String);

text_type!(Text, "a criterion");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the ticket has no criterion {0}")]
pub struct Unknown(pub Id);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchecked {
    next: u32,
    items: Vec<Criterion>,
}

#[derive(Debug, Error)]
enum Inconsistent {
    #[error("two criteria have the id {0}")]
    Duplicate(Id),
    #[error("`next` must be above every criterion's number, and {0} is not below it")]
    NextTooLow(Id),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> Id {
        text.parse().unwrap()
    }

    #[test]
    fn a_removed_id_is_never_given_out_again() {
        let mut criteria = Criteria::default();
        for text in ["one", "two", "three"] {
            criteria.add(text.parse().unwrap());
        }
        criteria.remove(id("c3")).unwrap();
        criteria.remove(id("c1")).unwrap();
        criteria
            .reword(id("c2"), "second".parse().unwrap())
            .unwrap();
        assert_eq!(criteria.add("four".parse().unwrap()), id("c4"));
        let ids: Vec<_> = criteria.items().iter().map(|item| item.id).collect();
        assert_eq!(ids, [id("c2"), id("c4")]);
        assert_eq!(criteria.remove(id("c1")), Err(Unknown(id("c1"))));
    }

    #[test]
    fn criteria_that_could_reuse_an_id_are_refused() {
        for content in [
            r#"{"next":2,"items":[{"id":"c2","text":"a"}]}"#,
            r#"{"next":3,"items":[{"id":"c1","text":"a"},{"id":"c1","text":"b"}]}"#,
        ] {
            assert!(serde_json::from_str::<Criteria>(content).is_err());
        }
    }

    #[test]
    fn only_the_plain_form_of_an_id_parses() {
        for text in ["", "c", "c0", "c01", "c+1", "C1", "1", "c1 "] {
            assert!(text.parse::<Id>().is_err(), "{text:?}");
        }
    }
}
