use std::fmt::{self, Formatter};

use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Reviews(Vec<Review>);

impl Reviews {
    pub fn items(&self) -> &[Review] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> Deserialize<'de> for Reviews {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(ReviewsVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub skill: Skill,
}

text_type!(Skill, "a skill");

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the skill `{0}` is already used by an earlier review")]
pub struct Duplicate(Skill);

struct ReviewsVisitor;

impl<'de> Visitor<'de> for ReviewsVisitor {
    type Value = Reviews;

    fn expecting(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("a list of `[[reviews]]` tables")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Reviews, A::Error> {
        let mut reviews = Vec::new();
        while let Some(review) = entries.next_element_seed(ReviewAfter(&reviews))? {
            reviews.push(review);
        }
        Ok(Reviews(reviews))
    }
}

struct ReviewAfter<'a>(&'a [Review]);

impl<'de> DeserializeSeed<'de> for ReviewAfter<'_> {
    type Value = Review;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Review, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for ReviewAfter<'_> {
    type Value = Review;

    fn expecting(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("a table with a `skill`")
    }

    fn visit_map<A: MapAccess<'de>>(self, fields: A) -> Result<Review, A::Error> {
        let review = Review::deserialize(MapAccessDeserializer::new(fields))?;
        match self.0.iter().any(|earlier| earlier.skill == review.skill) {
            true => Err(A::Error::custom(Duplicate(review.skill))),
            false => Ok(review),
        }
    }
}
