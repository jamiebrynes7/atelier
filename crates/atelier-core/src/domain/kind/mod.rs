use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::run;

const NONE: &str = "change";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    pub name: Name,
    pub description: String,
    pub ready: Option<String>,
    pub work: Option<Work>,
}

impl Kind {
    pub fn delivers(&self) -> Option<Deliverable> {
        self.work.as_ref().map(|work| work.delivers)
    }

    pub fn work_text(&self) -> Option<&str> {
        self.work.as_ref()?.text.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub delivers: Deliverable,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

impl Name {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn stands_for_none(&self) -> bool {
        self.0 == NONE
    }
}

impl FromStr for Name {
    type Err = InvalidName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_word = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase());
        match text.split('-').all(is_word) {
            true => Ok(Self(text.to_owned())),
            false => Err(InvalidName),
        }
    }
}

impl TryFrom<String> for Name {
    type Error = InvalidName;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Name> for String {
    fn from(name: Name) -> Self {
        name.0
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the name of a kind is lowercase words joined by hyphens")]
pub struct InvalidName;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Deliverable {
    PullRequest,
    Answer,
}

impl Display for Deliverable {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::PullRequest => "pull-request",
            Self::Answer => "answer",
        })
    }
}

impl From<run::Kind> for Deliverable {
    fn from(kind: run::Kind) -> Self {
        match kind {
            run::Kind::Change => Self::PullRequest,
            run::Kind::Probe => Self::Answer,
        }
    }
}

impl From<Deliverable> for run::Kind {
    fn from(deliverable: Deliverable) -> Self {
        match deliverable {
            Deliverable::PullRequest => Self::Change,
            Deliverable::Answer => Self::Probe,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    Feature,
    Bug,
    Refactor,
    Chore,
    Probe,
    Idea,
}

impl BuiltIn {
    const ALL: [Self; 6] = [
        Self::Feature,
        Self::Bug,
        Self::Refactor,
        Self::Chore,
        Self::Probe,
        Self::Idea,
    ];

    fn description(self) -> &'static str {
        match self {
            Self::Feature => "The user gets new behaviour, or what there is gets faster",
            Self::Bug => "Something doesn't behave as it should",
            Self::Refactor => "The code gets better, and its behaviour stays the same",
            Self::Chore => "Something has to be set up, updated or tidied",
            Self::Probe => "A question has to be answered before something else can go on",
            Self::Idea => "It isn't clear yet what should be done",
        }
    }

    fn delivers(self) -> Option<Deliverable> {
        match self {
            Self::Feature | Self::Bug | Self::Refactor | Self::Chore => {
                Some(Deliverable::PullRequest)
            }
            Self::Probe => Some(Deliverable::Answer),
            Self::Idea => None,
        }
    }

    fn ready(self) -> &'static str {
        match self {
            Self::Feature => include_str!("feature/ready.md"),
            Self::Bug => include_str!("bug/ready.md"),
            Self::Refactor => include_str!("refactor/ready.md"),
            Self::Chore => include_str!("chore/ready.md"),
            Self::Probe => include_str!("probe/ready.md"),
            Self::Idea => include_str!("idea/ready.md"),
        }
    }

    fn work_text(self) -> Option<&'static str> {
        match self {
            Self::Feature => Some(include_str!("feature/work.md")),
            Self::Bug => Some(include_str!("bug/work.md")),
            Self::Refactor => Some(include_str!("refactor/work.md")),
            Self::Chore => Some(include_str!("chore/work.md")),
            Self::Probe | Self::Idea => None,
        }
    }
}

impl From<BuiltIn> for Name {
    fn from(kind: BuiltIn) -> Self {
        let name = match kind {
            BuiltIn::Feature => "feature",
            BuiltIn::Bug => "bug",
            BuiltIn::Refactor => "refactor",
            BuiltIn::Chore => "chore",
            BuiltIn::Probe => "probe",
            BuiltIn::Idea => "idea",
        };
        Self(name.to_owned())
    }
}

impl From<BuiltIn> for Kind {
    fn from(kind: BuiltIn) -> Self {
        Self {
            name: kind.into(),
            description: kind.description().to_owned(),
            ready: Some(kind.ready().to_owned()),
            work: kind.delivers().map(|delivers| Work {
                delivers,
                text: kind.work_text().map(str::to_owned),
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Kinds(Vec<Kind>);

impl Kinds {
    pub(crate) fn built_in() -> Self {
        Self(BuiltIn::ALL.map(Kind::from).into())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Kind> {
        self.0.iter()
    }

    pub fn get(&self, name: &Name) -> Result<&Kind, Unknown> {
        let found = self.iter().find(|kind| kind.name == *name);
        found.ok_or_else(|| Unknown {
            name: name.clone(),
            known: self.iter().map(|kind| kind.name.clone()).collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("there is no kind `{name}`; the kinds are {}", listed(known))]
pub struct Unknown {
    name: Name,
    known: Vec<Name>,
}

fn listed(names: &[Name]) -> String {
    let names: Vec<_> = names.iter().map(Name::as_str).collect();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::instructions::{Scope, Template};

    #[test]
    fn a_name_is_lowercase_words_joined_by_hyphens() {
        for text in ["bug", "security-fix", "a-b-c"] {
            assert_eq!(text.parse::<Name>().unwrap().as_str(), text);
        }
        for text in [
            "", "-", "Bug", "bug-", "-bug", "a--b", "a b", "a_b", "../a", "bug2",
        ] {
            assert_eq!(text.parse::<Name>(), Err(InvalidName), "{text:?}");
        }
    }

    #[test]
    fn the_name_of_each_built_in_kind_is_valid_and_finds_it() {
        let kinds = Kinds::built_in();
        for built_in in BuiltIn::ALL {
            let name = Name::from(built_in);
            assert_eq!(name.as_str().parse(), Ok(name.clone()));
            assert_eq!(*kinds.get(&name).unwrap(), Kind::from(built_in));
        }
    }

    #[test]
    fn each_built_in_work_text_is_a_valid_template_of_what_it_delivers() {
        for kind in Kinds::built_in().iter() {
            if let Some(Work {
                delivers,
                text: Some(text),
            }) = &kind.work
            {
                Template::parse(Scope::from(*delivers), text.clone()).unwrap();
            }
        }
    }

    #[test]
    fn every_kind_that_delivers_has_its_proof_written_as_criteria() {
        for kind in Kinds::built_in().iter() {
            let ready = kind.ready.as_ref().unwrap();
            let asks = ready.contains("written as criteria on the ticket");
            assert_eq!(asks, kind.delivers().is_some(), "{}", kind.name);
        }
    }
}
