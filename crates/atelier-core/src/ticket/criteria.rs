use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ticket::fields::CriterionText;

const PREFIX: char = 'c';

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "UncheckedCriteria")]
pub struct Criteria {
    next: u32,
    items: Vec<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: CriterionId,
    pub text: CriterionText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CriterionId(u32);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` is not a criterion id, which looks like `c1`")]
pub struct InvalidCriterionId(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the ticket has no criterion {0}")]
pub struct UnknownCriterion(pub CriterionId);

#[derive(Debug, Error)]
enum InconsistentCriteria {
    #[error("two criteria have the id {0}")]
    Duplicate(CriterionId),
    #[error("`next` must be above every criterion's number, and {0} is not below it")]
    NextTooLow(CriterionId),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedCriteria {
    next: u32,
    items: Vec<Criterion>,
}

impl Criteria {
    pub fn items(&self) -> &[Criterion] {
        &self.items
    }

    pub(crate) fn add(&mut self, text: CriterionText) -> CriterionId {
        let id = CriterionId(self.next);
        self.next += 1;
        self.items.push(Criterion { id, text });
        id
    }

    pub(crate) fn reword(
        &mut self,
        id: CriterionId,
        text: CriterionText,
    ) -> Result<(), UnknownCriterion> {
        let index = self.position(id)?;
        self.items[index].text = text;
        Ok(())
    }

    pub(crate) fn remove(&mut self, id: CriterionId) -> Result<(), UnknownCriterion> {
        let index = self.position(id)?;
        self.items.remove(index);
        Ok(())
    }

    fn position(&self, id: CriterionId) -> Result<usize, UnknownCriterion> {
        self.items
            .iter()
            .position(|criterion| criterion.id == id)
            .ok_or(UnknownCriterion(id))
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

impl TryFrom<UncheckedCriteria> for Criteria {
    type Error = InconsistentCriteria;

    fn try_from(criteria: UncheckedCriteria) -> Result<Self, Self::Error> {
        let UncheckedCriteria { next, items } = criteria;
        let mut seen = BTreeSet::new();
        for Criterion { id, .. } in &items {
            if !seen.insert(*id) {
                return Err(InconsistentCriteria::Duplicate(*id));
            }
            if id.0 >= next {
                return Err(InconsistentCriteria::NextTooLow(*id));
            }
        }
        Ok(Self { next, items })
    }
}

impl FromStr for CriterionId {
    type Err = InvalidCriterionId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.strip_prefix(PREFIX)
            .and_then(|number| number.parse().ok())
            .map(Self)
            .filter(|id| id.0 > 0 && id.to_string() == text)
            .ok_or_else(|| InvalidCriterionId(text.to_owned()))
    }
}

impl TryFrom<String> for CriterionId {
    type Error = InvalidCriterionId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<CriterionId> for String {
    fn from(id: CriterionId) -> Self {
        id.to_string()
    }
}

impl Display for CriterionId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{PREFIX}{}", self.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> CriterionId {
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
        assert_eq!(criteria.remove(id("c1")), Err(UnknownCriterion(id("c1"))));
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
            assert!(text.parse::<CriterionId>().is_err(), "{text:?}");
        }
    }
}
