use std::fmt::{self, Display, Formatter};

use crate::domain::continuation::Continuation;
use crate::domain::criteria::Criterion;
use crate::domain::instructions::{Instructions, KindOfWork, Values};
use crate::domain::passage::Passage;
use crate::domain::report::{Change, FollowUp, Statement, Verdict};
use crate::domain::repository::PullRequest;
use crate::domain::run::{self, Kind};
use crate::domain::ticket;
use crate::domain::title::Title;

const REQUESTS: &str = include_str!("requests.md");
const REPORT: &str = "End your work by calling the tool `atelier_report`. A report that is only in this chat doesn't count. The tool describes its fields and checks them. If it refuses the report, the answer names everything that is wrong: correct all of it and send the whole report again, until it is accepted.";
const FOLLOW_UPS: &str = "Separate work belongs in `follow_ups` only if it can't be done now. The default is to fix it in this pull request.";

#[derive(Debug)]
pub(crate) struct Brief<'a> {
    pub(crate) values: &'a Values<'a>,
    pub(crate) context: &'a Passage,
    pub(crate) start: Start<'a>,
    pub(crate) probes: &'a [AnsweredProbe],
    pub(crate) about_repository: Option<&'a Passage>,
    pub(crate) instructions: &'a Instructions,
}

#[derive(Debug)]
pub(crate) struct AnsweredProbe {
    pub(crate) id: ticket::Id,
    pub(crate) title: Title,
    pub(crate) outcome: Passage,
}

#[derive(Debug)]
pub(crate) enum Start<'a> {
    Afresh {
        worktree: Worktree,
        previous: Option<&'a Passage>,
    },
    Continuing(Handover<'a>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Worktree {
    New,
    Shared,
}

#[derive(Debug)]
pub(crate) struct Handover<'a> {
    pub(crate) continuation: &'a Continuation,
    pub(crate) pull_request: Option<&'a PullRequest>,
    pub(crate) report: Option<(&'a run::Id, &'a Change)>,
    pub(crate) statements: Vec<Statement<'a>>,
    pub(crate) uncommitted: Uncommitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Uncommitted {
    Nothing,
    Something,
}

impl Brief<'_> {
    fn place_afresh(&self, f: &mut Formatter<'_>, worktree: Worktree) -> fmt::Result {
        let Values {
            run, base_branch, ..
        } = self.values;
        match worktree {
            Worktree::New => write!(
                f,
                "You are in a worktree made for this run, on the new branch `{}`.",
                run.branch
            )?,
            Worktree::Shared => write!(
                f,
                "You are in the worktree that earlier runs of this ticket used, on the new branch `{}`. Files that git ignores, such as build output, can be left from them. Their branches are still there; leave them alone.",
                run.branch
            )?,
        }
        writeln!(
            f,
            " The branch starts from commit `{commit}`, the latest on `origin/{base}` at dispatch.\n\nTo see only this run's changes, compare with that commit, as in `git diff {commit}...HEAD`, and tell anyone who reviews them to do the same: `origin/{base}` can be older or newer than it. If you later rebase on or merge a newer `origin/{base}`, compare with the commit you took in instead.\n",
            commit = run.base_commit,
            base = base_branch
        )
    }

    fn place_after(&self, f: &mut Formatter<'_>, handover: &Handover<'_>) -> fmt::Result {
        let Values {
            run, base_branch, ..
        } = self.values;
        let Continuation {
            run: earlier, from, ..
        } = handover.continuation;
        writeln!(
            f,
            "It continues run `{earlier}`, whose worker is gone. You are in the same worktree, on the same branch `{}`, and start from commit `{from}`.\n",
            run.branch
        )?;
        writeln!(
            f,
            "{}\n",
            match handover.uncommitted {
                Uncommitted::Nothing => "The worktree has no uncommitted work.",
                Uncommitted::Something =>
                    "The worktree has uncommitted work that the earlier worker left. Look at it with `git status` and `git diff` before you change anything, and decide what to keep.",
            }
        )?;
        match handover.pull_request {
            Some(pull_request) => writeln!(f, "The pull request is {pull_request}.\n")?,
            None => writeln!(
                f,
                "No earlier run reported a pull request. Check on GitHub whether the branch has one before you open one.\n"
            )?,
        }
        writeln!(
            f,
            "The whole change is `git diff {commit}...HEAD`: that commit is where the branch left `origin/{base}`. What this run changes is `git diff {from} HEAD`. If you rebase on or merge a newer `origin/{base}`, compare the whole change with the commit you took in instead.\n",
            commit = run.base_commit,
            base = base_branch
        )
    }
}

impl Display for Brief<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Values { id, run, title, .. } = self.values;
        writeln!(f, "# {}\n", title)?;
        writeln!(
            f,
            "You are carrying out run `{id}`, a {} in the repository {}. This brief holds everything you were given for it.\n",
            run.kind, run.repository
        )?;
        match &self.start {
            Start::Afresh { worktree, previous } => {
                self.place_afresh(f, *worktree)?;
                writeln!(f, "## Task\n\n{}\n", self.context)?;
                if let Some(previous) = previous {
                    writeln!(
                        f,
                        "## What went wrong before\n\nThis is not the first attempt. What the earlier work got wrong:\n\n{previous}\n"
                    )?;
                }
            }
            Start::Continuing(handover) => {
                self.place_after(f, handover)?;
                writeln!(
                    f,
                    "## Why the work goes on\n\nThe reason is `{because}`: {}.\n\n{}\n",
                    handover.continuation.because.explained(),
                    self.context,
                    because = handover.continuation.because
                )?;
            }
        }
        if !self.probes.is_empty() {
            writeln!(
                f,
                "## Outcomes of probes\n\nThis ticket waited for these probes. Each entry says what the probe found and what the user decided because of it.\n"
            )?;
        }
        for AnsweredProbe { id, title, outcome } in self.probes {
            writeln!(f, "### {id}: {title}\n\n{outcome}\n")?;
        }
        if !run.criteria.is_empty() {
            writeln!(f, "## Criteria\n")?;
            writeln!(
                f,
                "{}\n",
                match run.kind {
                    Kind::Change => "The change is checked against each of these:",
                    Kind::Probe => "The answer is checked against each of these:",
                }
            )?;
            for Criterion { id, text } in &run.criteria {
                writeln!(f, "- {id}: {text}")?;
            }
            writeln!(f)?;
        }
        if let Start::Continuing(handover) = &self.start {
            write!(
                f,
                "{}",
                EarlierReport {
                    report: handover.report,
                    statements: &handover.statements,
                    criteria: &run.criteria,
                }
            )?;
        }
        if let Some(about) = self.about_repository {
            writeln!(f, "## About {}\n\n{about}\n", run.repository)?;
        }
        if let Some(KindOfWork { name, text }) = &self.instructions.kind {
            writeln!(f, "## This kind of work: {name}\n\n{text}\n")?;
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

#[derive(Debug)]
struct EarlierReport<'a> {
    report: Option<(&'a run::Id, &'a Change)>,
    statements: &'a [Statement<'a>],
    criteria: &'a [Criterion],
}

impl Display for EarlierReport<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "## What was reported before\n")?;
        let Some((id, report)) = self.report else {
            return writeln!(
                f,
                "No earlier run reported anything. See from the commits and the worktree how far the work got.\n"
            );
        };
        writeln!(
            f,
            "Run `{id}` reported the change as {}:\n\n{}\n",
            report.outcome, report.summary
        )?;
        let latest = Statement::latest_on_each(self.statements.iter().copied());
        let of_this_run = self.criteria.iter();
        let latest: Vec<_> = of_this_run
            .filter_map(|criterion| Some((criterion, latest.get(&criterion.id)?)))
            .collect();
        if !latest.is_empty() {
            writeln!(f, "What was last said of the criteria:\n")?;
        }
        for (criterion, statement) in &latest {
            write!(f, "- {}", criterion.id)?;
            if statement.criterion != *criterion {
                write!(f, ", as it was worded then,")?;
            }
            match statement.verdict {
                Verdict::Met { .. } => write!(f, " is met")?,
                Verdict::Unmet { .. } => write!(f, " is not met")?,
            }
            if statement.run != id {
                write!(f, ", said run `{}`", statement.run)?;
            }
            let (Verdict::Met { evidence: why } | Verdict::Unmet { reason: why }) =
                statement.verdict;
            writeln!(f, ": {}", in_item(why))?;
        }
        if !latest.is_empty() {
            writeln!(f)?;
        }
        if !report.decisions.is_empty() {
            writeln!(f, "The decisions of `{id}`:\n")?;
            for decision in &report.decisions {
                writeln!(f, "- {}", in_item(decision))?;
            }
            writeln!(f)?;
        }
        if !report.follow_ups.is_empty() {
            writeln!(f, "What `{id}` left for later:\n")?;
            for FollowUp { title, why_not_now } in &report.follow_ups {
                writeln!(f, "- {}: {}", in_item(title), in_item(why_not_now))?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

fn in_item(passage: &Passage) -> String {
    passage.to_string().replace('\n', "\n  ")
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::domain::continuation::Cause;
    use crate::domain::host;
    use crate::domain::run::Run;
    use crate::domain::ticket::ReviewLevel;

    const COMMIT: &str = "1e36698bc421c0d3fcce19d287afb10c4cef5397";

    fn brief(kind: Kind) -> String {
        brief_of(
            kind,
            Start::Afresh {
                worktree: Worktree::New,
                previous: Some(&"It hid them.".parse().unwrap()),
            },
        )
    }

    fn brief_of(kind: Kind, start: Start) -> String {
        let run = Run {
            kind,
            ticket_kind: None,
            repository: "site".parse().unwrap(),
            host: host::Name::Local,
            branch: "t-7k2m-02-show-stale-prs".parse().unwrap(),
            base_commit: COMMIT.parse().unwrap(),
            criteria: vec![Criterion {
                id: "c1".parse().unwrap(),
                text: "Works".parse().unwrap(),
            }],
            criteria_chosen: false,
            dispatched_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            continues: None,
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
            start,
            probes: &[AnsweredProbe {
                id: "t-3hq8".parse().unwrap(),
                title: "How are PRs listed?".parse().unwrap(),
                outcome: "By age.".parse().unwrap(),
            }],
            about_repository: Some(&"Uses `make`.".parse().unwrap()),
            instructions: &Instructions {
                kind: Some(KindOfWork {
                    name: "bug".parse().unwrap(),
                    text: "Find {{ it }}.".parse().unwrap(),
                }),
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
    fn a_brief_starts_as_the_plugin_recognises_it() {
        #[derive(Deserialize)]
        struct Contract {
            briefs: Vec<Sample>,
        }
        #[derive(Deserialize)]
        struct Sample {
            kind: Kind,
            start: String,
        }
        let contract = include_str!("../../../../../plugin/contract.json");
        let Contract { briefs } = serde_json::from_str(contract).unwrap();
        let kinds: Vec<_> = briefs.iter().map(|sample| sample.kind).collect();
        assert_eq!(kinds, [Kind::Change, Kind::Probe]);
        for Sample { kind, start } in briefs {
            let continuation = Continuation {
                run: "t-7k2m-01".parse().unwrap(),
                from: COMMIT.parse().unwrap(),
                because: Cause::Gap,
            };
            let continuing = Start::Continuing(Handover {
                continuation: &continuation,
                pull_request: None,
                report: None,
                statements: Vec::new(),
                uncommitted: Uncommitted::Nothing,
            });
            for brief in [brief(kind), brief_of(kind, continuing)] {
                assert!(brief.starts_with(&start), "{start}: {brief}");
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
                "## Outcomes of probes\n\n",
                "### t-3hq8: How are PRs listed?\n\nBy age.\n\n",
                "## Criteria\n\n",
                "- c1: Works\n\n",
                "## About site\n\nUses `make`.\n\n",
                "## This kind of work: bug\n\nFind {{ it }}.\n\n",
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
    fn a_shared_worktree_is_not_said_to_be_made_for_the_run() {
        let start = |worktree| Start::Afresh {
            worktree,
            previous: None,
        };
        let new = brief_of(Kind::Change, start(Worktree::New));
        let shared = brief_of(Kind::Change, start(Worktree::Shared));
        assert!(new.contains("a worktree made for this run"), "{new}");
        assert!(!shared.contains("made for this run"), "{shared}");
        assert!(shared.contains("on the new branch"), "{shared}");
    }

    #[test]
    fn a_handover_says_whether_there_is_uncommitted_work_a_pr_and_a_report() {
        let continuation = Continuation {
            run: "t-7k2m-01".parse().unwrap(),
            because: Cause::Conflict,
            from: COMMIT.parse().unwrap(),
        };
        let pull_request = "https://github.com/ada/site/pull/7".parse().unwrap();
        for (uncommitted, pull_request, expected) in [
            (
                Uncommitted::Nothing,
                None,
                [
                    "has no uncommitted work",
                    "No earlier run reported a pull request",
                ],
            ),
            (
                Uncommitted::Something,
                Some(&pull_request),
                [
                    "has uncommitted work",
                    "The pull request is https://github.com/ada/site/pull/7.",
                ],
            ),
        ] {
            let brief = brief_of(
                Kind::Change,
                Start::Continuing(Handover {
                    continuation: &continuation,
                    pull_request,
                    report: None,
                    statements: Vec::new(),
                    uncommitted,
                }),
            );
            for part in expected {
                assert!(brief.contains(part), "{part}: {brief}");
            }
            for part in [
                "The reason is `conflict`",
                "No earlier run reported anything",
            ] {
                assert!(brief.contains(part), "{part}: {brief}");
            }
            assert!(!brief.contains("## Task"), "{brief}");
        }
    }

    #[test]
    fn a_question_is_said_to_stand_on_its_own() {
        for rule in [
            "A question stands on its own. The user sees only what you ask and your messages, not your reasoning, the output of your tools or your files.",
            "The user may see only the prompt",
            "in the last message of your turn, or behind the link",
        ] {
            assert!(REQUESTS.contains(rule), "{REQUESTS}");
        }
    }
}
