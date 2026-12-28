use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use thiserror::Error;

use crate::domain::criteria::Criterion;
use crate::domain::repository::{self, Branch};
use crate::domain::run::{self, Kind, Run};
use crate::domain::ticket::ReviewLevel;
use crate::domain::title::Title;

const CHANGE: &str = include_str!("change.md");
const PROBE: &str = include_str!("probe.md");
const FULL_REVIEW: &str = "Ask the user to review the change and wait for their answer, with the review tool that this brief or the project names, or in this chat if neither names one. Address every comment, and ask again until the user approves.";
const LIGHT_REVIEW: &str = "The user has decided that this change needs no review of theirs, because it is mechanical and existing tests cover it. Go on to the next step. If it turned out not to be, ask the user to review it first.";

#[derive(Debug)]
pub(crate) struct Brief<'a> {
    pub(crate) id: &'a run::Id,
    pub(crate) run: &'a Run,
    pub(crate) title: &'a Title,
    pub(crate) review: ReviewLevel,
    pub(crate) base_branch: &'a Branch,
    pub(crate) context: &'a Passage,
    pub(crate) previous: Option<&'a Passage>,
    pub(crate) about_repository: Option<&'a Passage>,
}

impl Brief<'_> {
    fn workflow(&self) -> String {
        let template = match self.run.kind {
            Kind::Change => CHANGE,
            Kind::Probe => PROBE,
        };
        let review = match self.review {
            ReviewLevel::Full => FULL_REVIEW,
            ReviewLevel::Light => LIGHT_REVIEW,
        };
        let criteria: Vec<_> = self
            .run
            .criteria
            .iter()
            .map(|Criterion { id, .. }| {
                format!("\n    {{\"id\": \"{id}\", \"met\": true, \"evidence\": \"...\"}}")
            })
            .collect();
        let criteria = match &criteria[..] {
            [] => String::new(),
            entries => entries.join(",") + "\n  ",
        };
        template
            .replace("{{run}}", &self.id.to_string())
            .replace("{{review}}", review)
            .replace("{{criteria}}", &criteria)
            .replace("{{base_branch}}", self.base_branch.as_str())
    }

    fn repository(&self) -> &repository::Name {
        &self.run.repository
    }
}

impl Display for Brief<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self { id, run, .. } = self;
        writeln!(f, "# {}\n", self.title)?;
        writeln!(
            f,
            "You are carrying out run `{id}`, a {} in the repository {}. This brief holds everything you were given for it.\n",
            run.kind,
            self.repository()
        )?;
        writeln!(
            f,
            "You are in a worktree made for this run, on the new branch `{}`. It starts from commit `{commit}`, the latest on `origin/{base}` at dispatch.\n\nTo see only this run's changes, compare with that commit, as in `git diff {commit}...HEAD`, and tell anyone who reviews them to do the same: `origin/{base}` can be older or newer than it. If you later rebase on or merge a newer `origin/{base}`, compare with the commit you took in instead.\n",
            run.branch,
            commit = run.base_commit,
            base = self.base_branch
        )?;
        writeln!(f, "## Task\n\n{}\n", self.context)?;
        if let Some(previous) = self.previous {
            writeln!(
                f,
                "## What went wrong before\n\nThis is not the first attempt. What the earlier work got wrong:\n\n{previous}\n"
            )?;
        }
        if !run.criteria.is_empty() {
            writeln!(f, "## Criteria\n")?;
            writeln!(
                f,
                "{}\n",
                match run.kind {
                    Kind::Change => "The change is checked against each of these:",
                    Kind::Probe =>
                        "The ticket will be checked against these later. This probe does not have to meet them:",
                }
            )?;
            for Criterion { id, text } in &run.criteria {
                writeln!(f, "- {id}: {text}")?;
            }
            writeln!(f)?;
        }
        if let Some(about) = self.about_repository {
            writeln!(f, "## About {}\n\n{about}\n", self.repository())?;
        }
        f.write_str(&self.workflow())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage(String);

impl FromStr for Passage {
    type Err = Blank;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim() {
            "" => Err(Blank),
            _ => Ok(Self(text.trim_end().trim_start_matches('\n').to_owned())),
        }
    }
}

impl Display for Passage {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("it has no text")]
pub struct Blank;

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::domain::host;

    fn brief(kind: Kind, criteria: &[(&str, &str)], review: ReviewLevel) -> String {
        let id: run::Id = "t-7k2m-02".parse().unwrap();
        let run = Run {
            kind,
            repository: "site".parse().unwrap(),
            host: host::Name::Local,
            branch: "t-7k2m-02-show-stale-prs".parse().unwrap(),
            base_commit: "1e36698bc421c0d3fcce19d287afb10c4cef5397".parse().unwrap(),
            criteria: criteria
                .iter()
                .map(|(id, text)| Criterion {
                    id: id.parse().unwrap(),
                    text: text.parse().unwrap(),
                })
                .collect(),
            dispatched_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            worker: None,
            end: None,
        };
        Brief {
            id: &id,
            run: &run,
            title: &"Show stale PRs".parse().unwrap(),
            review,
            base_branch: &"release/1".parse().unwrap(),
            context: &"Keep `{{run}}` as it is.".parse().unwrap(),
            previous: None,
            about_repository: None,
        }
        .to_string()
    }

    fn example(brief: &str) -> Value {
        let (_, report) = brief.split_once("```atelier-report\n").unwrap();
        let (report, _) = report.split_once("```").unwrap();
        serde_json::from_str(report).unwrap()
    }

    #[test]
    fn the_example_report_is_json_for_this_run() {
        let criteria = [("c1", "Works \"well\""), ("c3", "Is fast")];
        let report = example(&brief(Kind::Change, &criteria, ReviewLevel::Full));
        assert_eq!(report["run"], "t-7k2m-02");
        assert_eq!(report["criteria"][0]["id"], "c1");
        assert_eq!(report["criteria"][1]["id"], "c3");

        let report = example(&brief(Kind::Change, &[], ReviewLevel::Full));
        assert_eq!(report["criteria"], serde_json::json!([]));
        let report = example(&brief(Kind::Probe, &criteria, ReviewLevel::Full));
        assert_eq!(report["run"], "t-7k2m-02");
        assert!(report["answer"].is_string());
    }

    #[test]
    fn only_the_template_is_filled_in() {
        for kind in [Kind::Change, Kind::Probe] {
            let brief = brief(kind, &[("c1", "Works")], ReviewLevel::Light);
            assert!(brief.contains("Keep `{{run}}` as it is."), "{brief}");
            assert_eq!(brief.matches("{{").count(), 1, "{brief}");
        }
    }

    #[test]
    fn the_review_level_decides_whether_the_user_reviews() {
        let full = brief(Kind::Change, &[], ReviewLevel::Full);
        let light = brief(Kind::Change, &[], ReviewLevel::Light);
        assert!(full.contains(FULL_REVIEW) && !full.contains(LIGHT_REVIEW));
        assert!(light.contains(LIGHT_REVIEW) && !light.contains(FULL_REVIEW));
    }
}
