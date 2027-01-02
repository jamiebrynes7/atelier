use std::str::FromStr;

use serde::Deserialize;
use thiserror::Error;

use crate::domain::instructions::{self, Scope, Template};
use crate::domain::kind::look::{Color, Given, Icon, InvalidLook, Look};
use crate::domain::kind::{BuiltIn, Deliverable, InvalidName, Kind, Name, Work};

text_type!(Description, "a description");

#[derive(Debug, Default)]
pub(crate) struct Definition {
    pub(crate) config: Option<Config>,
    pub(crate) ready: Option<String>,
    pub(crate) work: Option<String>,
}

impl Definition {
    pub(crate) fn problem_of_look(&self) -> Option<Invalid> {
        let invalid = self.config.as_ref()?.problem_of_look()?;
        Some(Part::Config.is(Problem::Look(invalid)))
    }

    pub(crate) fn of(self, name: DefinableName) -> Result<Kind, Invalid> {
        let config = self.config;
        let mut kind = match BuiltIn::named(&name.0) {
            Some(built_in) => config.unwrap_or_default().replacing(built_in)?,
            None => config
                .ok_or_else(|| Part::Config.is(Problem::NoConfig))?
                .defining(name)?,
        };
        if let Some(ready) = self.ready {
            if ready.trim().is_empty() {
                return Err(Part::Ready.is(Problem::Blank));
            }
            kind.ready = Some(ready);
        }
        if let (Some(text), Some(work)) = (self.work, &mut kind.work) {
            if text.trim().is_empty() {
                return Err(Part::Work.is(Problem::Blank));
            }
            Template::parse(Scope::from(work.delivers), text.clone())
                .map_err(|invalid| Part::Work.is(Problem::Template(invalid)))?;
            work.text = Some(text);
        }
        Ok(kind)
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    description: Option<Description>,
    delivers: Option<Deliverable>,
    icon: Option<Given<Icon>>,
    color: Option<Given<Color>>,
}

impl Config {
    fn problem_of_look(&self) -> Option<InvalidLook> {
        match (&self.icon, &self.color) {
            (Some(Given::Invalid), _) => Some(InvalidLook::Icon),
            (_, Some(Given::Invalid)) => Some(InvalidLook::Color),
            _ => None,
        }
    }

    fn replacing(self, built_in: BuiltIn) -> Result<Kind, Invalid> {
        let mut kind = Kind::from(built_in);
        if let Some(built_in) = kind.delivers()
            && self.delivers.is_some_and(|own| own != built_in)
        {
            return Err(Part::Config.is(Problem::DeliversOther(built_in)));
        }
        kind.look = look_from(self.icon, self.color, kind.look);
        if let Some(description) = self.description {
            kind.description = description.into();
        }
        Ok(kind)
    }

    fn defining(self, name: DefinableName) -> Result<Kind, Invalid> {
        let missing = |key| Part::Config.is(Problem::NoKey(key));
        let look = look_from(self.icon, self.color, Look::default());
        let description = self.description.ok_or_else(|| missing("description"))?;
        Ok(Kind {
            name: name.0,
            description: description.into(),
            look,
            ready: None,
            work: Some(Work {
                delivers: self.delivers.ok_or_else(|| missing("delivers"))?,
                text: None,
            }),
        })
    }
}

fn look_from(icon: Option<Given<Icon>>, color: Option<Given<Color>>, other: Look) -> Look {
    Look {
        icon: icon.map_or(other.icon, Given::or_default),
        color: color.map_or(other.color, Given::or_default),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Config,
    Ready,
    Work,
}

impl Part {
    pub(crate) const ALL: [Self; 3] = [Self::Config, Self::Ready, Self::Work];

    fn is(self, problem: Problem) -> Invalid {
        Invalid {
            part: self,
            problem,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Invalid {
    pub(crate) part: Part,
    pub(crate) problem: Problem,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Problem {
    #[error("the file is missing, and only a built-in kind can do without it")]
    NoConfig,
    #[error("`{0}` is missing, and only a built-in kind can do without it")]
    NoKey(&'static str),
    #[error("a built-in kind can't change what it delivers, which is `{0}` here")]
    DeliversOther(Deliverable),
    #[error("the file is empty; write the text, or remove the file")]
    Blank,
    #[error(transparent)]
    Template(instructions::Invalid),
    #[error(transparent)]
    Look(InvalidLook),
}

#[derive(Debug)]
pub(crate) struct DefinableName(Name);

impl FromStr for DefinableName {
    type Err = NotDefinable;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let name: Name = text.parse()?;
        if name.stands_for_none() {
            return Err(NotDefinable::StandsForNone);
        }
        match BuiltIn::named(&name) {
            Some(BuiltIn::Idea) => Err(NotDefinable::Idea),
            _ => Ok(Self(name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NotDefinable {
    #[error(transparent)]
    Name(#[from] InvalidName),
    #[error("no kind can be named `change`, which stands for no kind in old tickets")]
    StandsForNone,
    #[error("the kind `idea` can't be redefined")]
    Idea,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(description: Option<&str>, delivers: Option<Deliverable>) -> Config {
        Config {
            description: description.map(|text| text.parse().unwrap()),
            delivers,
            ..Config::default()
        }
    }

    fn looking(icon: &str, color: &str) -> Config {
        Config {
            icon: Some(icon.into()),
            color: Some(color.into()),
            ..config(Some("a"), Some(Deliverable::PullRequest))
        }
    }

    fn defined(name: &str, definition: Definition) -> Result<Kind, (Part, Problem)> {
        let defined = definition.of(name.parse().unwrap());
        defined.map_err(|Invalid { part, problem }| (part, problem))
    }

    #[test]
    fn a_built_in_kind_keeps_every_text_that_is_not_replaced() {
        let built_in = || Kind::from(BuiltIn::Bug);
        let delivers = Deliverable::PullRequest;
        let text = || "Look at {{ review_level }}.".to_owned();
        for (definition, expected) in [
            (Definition::default(), built_in()),
            (
                Definition {
                    config: Some(config(None, Some(delivers))),
                    ..Definition::default()
                },
                built_in(),
            ),
            (
                Definition {
                    config: Some(config(Some("It broke"), None)),
                    ..Definition::default()
                },
                Kind {
                    description: "It broke".to_owned(),
                    ..built_in()
                },
            ),
            (
                Definition {
                    ready: Some(text()),
                    ..Definition::default()
                },
                Kind {
                    ready: Some(text()),
                    ..built_in()
                },
            ),
            (
                Definition {
                    work: Some(text()),
                    ..Definition::default()
                },
                Kind {
                    work: Some(Work {
                        delivers,
                        text: Some(text()),
                    }),
                    ..built_in()
                },
            ),
        ] {
            assert_eq!(defined("bug", definition), Ok(expected));
        }
    }

    #[test]
    fn a_kind_has_the_look_it_names_and_else_a_default_one() {
        let look = |name, config| {
            let definition = Definition {
                config: Some(config),
                ..Definition::default()
            };
            defined(name, definition).unwrap().look
        };
        let plain = || config(Some("a"), Some(Deliverable::PullRequest));
        let of = |icon: &str, color| Look {
            icon: icon.parse().unwrap(),
            color,
        };
        for name in ["audit", "bug"] {
            let rocket = of("rocket", Color::Green);
            assert_eq!(look(name, looking("rocket", "green")), rocket);
            assert_eq!(look(name, looking("Rocket!", "#fff")), Look::default());
        }
        assert_eq!(look("audit", plain()), of("tag", Color::Gray));
        assert_eq!(look("bug", plain()), Look::from(BuiltIn::Bug));
        let only_color = Config {
            icon: None,
            ..looking("", "red")
        };
        assert_eq!(look("bug", only_color), of("bug", Color::Red));
    }

    #[test]
    fn a_built_in_kind_delivers_what_it_always_did() {
        for (name, other, own) in [
            ("bug", Deliverable::Answer, Deliverable::PullRequest),
            ("probe", Deliverable::PullRequest, Deliverable::Answer),
        ] {
            let definition = Definition {
                config: Some(config(None, Some(other))),
                ..Definition::default()
            };
            let problem = Problem::DeliversOther(own);
            assert_eq!(defined(name, definition), Err((Part::Config, problem)));
        }
    }

    #[test]
    fn a_new_kind_needs_both_keys_and_no_text() {
        let delivers = Some(Deliverable::Answer);
        for (config, problem) in [
            (None, Problem::NoConfig),
            (Some(config(None, delivers)), Problem::NoKey("description")),
            (Some(config(Some("a"), None)), Problem::NoKey("delivers")),
        ] {
            let definition = Definition {
                config,
                work: Some("Ask.".to_owned()),
                ..Definition::default()
            };
            assert_eq!(defined("audit", definition), Err((Part::Config, problem)));
        }
        let definition = Definition {
            config: Some(config(Some("a"), delivers)),
            ..Definition::default()
        };
        let kind = defined("audit", definition).unwrap();
        assert_eq!(kind.delivers(), delivers);
        assert_eq!((kind.ready.as_deref(), kind.work_text()), (None, None));
    }

    #[test]
    fn a_work_text_has_the_variables_of_what_its_kind_delivers() {
        let of = |delivers| Definition {
            config: Some(config(Some("a"), Some(delivers))),
            work: Some("{{ review_level }}".to_owned()),
            ..Definition::default()
        };
        defined("audit", of(Deliverable::PullRequest)).unwrap();
        let (part, problem) = defined("audit", of(Deliverable::Answer)).unwrap_err();
        assert_eq!(part, Part::Work);
        assert!(matches!(problem, Problem::Template(_)), "{problem}");
    }

    #[test]
    fn a_blank_text_is_refused() {
        let blank = || Some(" \n".to_owned());
        for (part, ready, work) in [(Part::Ready, blank(), None), (Part::Work, None, blank())] {
            let definition = Definition {
                config: None,
                ready,
                work,
            };
            assert_eq!(defined("bug", definition), Err((part, Problem::Blank)));
        }
    }

    #[test]
    fn some_names_can_not_be_defined() {
        for (name, reason) in [
            ("change", NotDefinable::StandsForNone),
            ("idea", NotDefinable::Idea),
            ("Bug", NotDefinable::Name(InvalidName)),
        ] {
            assert_eq!(name.parse::<DefinableName>().unwrap_err(), reason);
        }
    }
}
