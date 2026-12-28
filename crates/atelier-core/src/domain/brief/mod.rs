use std::fmt::{self, Display, Formatter};

use crate::domain::criteria::Criterion;
use crate::domain::instructions::{Instructions, Values};
use crate::domain::passage::Passage;
use crate::domain::run::Kind;

const REQUESTS: &str = include_str!("requests.md");
const REPORT: &str = "End your work by calling the tool `atelier_report`. A report that is only in this chat doesn't count. The tool describes its fields and checks them. If it refuses the report, the answer names everything that is wrong: correct all of it and send the whole report again, until it is accepted.";
const FOLLOW_UPS: &str = "Separate work belongs in `follow_ups` only if it can't be done now. The default is to fix it in this pull request.";

#[derive(Debug)]
pub(crate) struct Brief<'a> {
    pub(crate) values: &'a Values<'a>,
    pub(crate) context: &'a Passage,
    pub(crate) previous: Option<&'a Passage>,
    pub(crate) about_repository: Option<&'a Passage>,
    pub(crate) instructions: &'a Instructions,
}

impl Display for Brief<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Values {
            id,
            run,
            title,
            base_branch,
            ..
        } = self.values;
        writeln!(f, "# {}\n", title)?;
        writeln!(
            f,
            "You are carrying out run `{id}`, a {} in the repository {}. This brief holds everything you were given for it.\n",
            run.kind, run.repository
        )?;
        writeln!(
            f,
            "You are in a worktree made for this run, on the new branch `{}`. It starts from commit `{commit}`, the latest on `origin/{base}` at dispatch.\n\nTo see only this run's changes, compare with that commit, as in `git diff {commit}...HEAD`, and tell anyone who reviews them to do the same: `origin/{base}` can be older or newer than it. If you later rebase on or merge a newer `origin/{base}`, compare with the commit you took in instead.\n",
            run.branch,
            commit = run.base_commit,
            base = base_branch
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
            writeln!(f, "## About {}\n\n{about}\n", run.repository)?;
        }
        writeln!(f, "## How to work\n\n{}\n", self.instructions.work)?;
        writeln!(
            f,
            "## Asking the user\n\n{}\n\n{REQUESTS}",
            self.instructions.asking
        )?;
        writeln!(f, "## Report\n\n{REPORT}")?;
        match run.kind {
            Kind::Change => writeln!(f, "\n{FOLLOW_UPS}"),
            Kind::Probe => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::domain::host;
    use crate::domain::run::Run;
    use crate::domain::ticket::ReviewLevel;

    const COMMIT: &str = "1e36698bc421c0d3fcce19d287afb10c4cef5397";

    fn brief(kind: Kind) -> String {
        let run = Run {
            kind,
            repository: "site".parse().unwrap(),
            host: host::Name::Local,
            branch: "t-7k2m-02-show-stale-prs".parse().unwrap(),
            base_commit: COMMIT.parse().unwrap(),
            criteria: vec![Criterion {
                id: "c1".parse().unwrap(),
                text: "Works".parse().unwrap(),
            }],
            dispatched_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            worker: None,
            accepted: None,
            end: None,
        };
        Brief {
            values: &Values {
                id: &"t-7k2m-02".parse().unwrap(),
                run: &run,
                title: &"Show stale PRs".parse().unwrap(),
                base_branch: &"release/1".parse().unwrap(),
                review_level: ReviewLevel::Full,
            },
            context: &"Keep `{{ base_branch }}` as it is.".parse().unwrap(),
            previous: Some(&"It hid them.".parse().unwrap()),
            about_repository: Some(&"Uses `make`.".parse().unwrap()),
            instructions: &Instructions {
                work: "Work slowly.\n\n## Report\n\nNone.".parse().unwrap(),
                asking: "Ask by post.".parse().unwrap(),
            },
        }
        .to_string()
    }

    #[derive(Deserialize)]
    struct Contract {
        tools: Vec<String>,
    }

    #[test]
    fn a_worker_is_told_of_every_tool_and_of_no_block() {
        let contract = include_str!("../../../../../plugin/contract.json");
        let Contract { tools } = serde_json::from_str(contract).unwrap();
        assert!(!tools.is_empty());
        for kind in [Kind::Change, Kind::Probe] {
            let brief = brief(kind);
            for tool in &tools {
                assert!(brief.contains(&format!("`{tool}`")), "{tool}: {brief}");
            }
            for absent in ["```", "atelier-report"] {
                assert!(!brief.contains(absent), "{absent}: {brief}");
            }
        }
    }

    #[test]
    fn the_instructions_replace_nothing_of_the_other_sections() {
        for kind in [Kind::Change, Kind::Probe] {
            let brief = brief(kind);
            let mut rest = brief.as_str();
            for part in [
                "# Show stale PRs\n\n",
                "`t-7k2m-02`",
                "`t-7k2m-02-show-stale-prs`",
                COMMIT,
                "\n\n## Task\n\nKeep `{{ base_branch }}` as it is.\n\n",
                "## What went wrong before\n\n",
                "It hid them.\n\n",
                "## Criteria\n\n",
                "- c1: Works\n\n",
                "## About site\n\nUses `make`.\n\n",
                "## How to work\n\nWork slowly.\n\n## Report\n\nNone.\n\n",
                &format!("## Asking the user\n\nAsk by post.\n\n{REQUESTS}\n"),
                &format!("## Report\n\n{REPORT}\n"),
            ] {
                let found = rest.split_once(part);
                rest = found
                    .unwrap_or_else(|| panic!("{part} is not in: {rest}"))
                    .1;
            }
            let follow_ups = match kind {
                Kind::Change => format!("\n{FOLLOW_UPS}\n"),
                Kind::Probe => String::new(),
            };
            assert_eq!(rest, follow_ups);
        }
    }

    #[test]
    fn a_question_is_said_to_stand_on_its_own() {
        for rule in [
            "A question stands on its own. The user sees only your messages, not your reasoning, the output of your tools or your files.",
            "in the last message of your turn, or behind the link",
        ] {
            assert!(REQUESTS.contains(rule), "{REQUESTS}");
        }
    }
}
