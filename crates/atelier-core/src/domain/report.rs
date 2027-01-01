use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::domain::criteria::{self, Criterion};
use crate::domain::passage::Passage;
use crate::domain::repository::{Project, PullRequest, Remote};
use crate::domain::run::{self, Kind, Outcome, Run};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub reported_at: Timestamp,
    #[serde(flatten)]
    pub findings: Findings,
}

impl Report {
    pub fn pull_request(&self) -> Option<&PullRequest> {
        match &self.findings {
            Findings::Change(change) => change.pr.as_ref(),
            Findings::Probe(_) => None,
        }
    }

    pub(crate) fn parse(kind: Kind, content: &[u8]) -> Result<Self, serde_json::Error> {
        Ok(match kind {
            Kind::Change => serde_json::from_slice::<Record<Change>>(content)?.into(),
            Kind::Probe => serde_json::from_slice::<Record<Probe>>(content)?.into(),
        })
    }
}

#[derive(Deserialize)]
struct Record<F> {
    reported_at: Timestamp,
    #[serde(flatten)]
    findings: F,
}

impl<F: Into<Findings>> From<Record<F>> for Report {
    fn from(record: Record<F>) -> Self {
        Self {
            reported_at: record.reported_at,
            findings: record.findings.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Findings {
    Change(Change),
    Probe(Probe),
}

impl Findings {
    pub(crate) fn check(
        input: &Map<String, Value>,
        run: &Run,
        remote: &Remote,
    ) -> Result<Checked, Problems> {
        let mut check = Check::default();
        let findings = match run.kind {
            Kind::Change => {
                Change::check(&mut check, input, &run.criteria, remote).map(Self::Change)
            }
            Kind::Probe => Probe::check(&mut check, input).map(Self::Probe),
        };
        match findings {
            Some(findings) if check.problems.is_empty() => Ok(Checked {
                findings,
                ignored: check.ignored,
            }),
            Some(_) | None => Err(Problems(check.problems)),
        }
    }

    pub(crate) fn end_of_run(&self) -> Option<Outcome> {
        match self {
            Self::Change(change) => match change.outcome {
                ChangeOutcome::Completed => None,
                ChangeOutcome::Rejected => Some(Outcome::Rejected),
                ChangeOutcome::Failed => Some(Outcome::Failed),
            },
            Self::Probe(probe) => Some(match probe.outcome {
                ProbeOutcome::Answered => Outcome::Answered,
                ProbeOutcome::Failed => Outcome::Failed,
            }),
        }
    }
}

impl From<Change> for Findings {
    fn from(change: Change) -> Self {
        Self::Change(change)
    }
}

impl From<Probe> for Findings {
    fn from(probe: Probe) -> Self {
        Self::Probe(probe)
    }
}

#[derive(Debug)]
pub(crate) struct Checked {
    pub(crate) findings: Findings,
    pub(crate) ignored: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub outcome: ChangeOutcome,
    pub pr: Option<PullRequest>,
    pub summary: Passage,
    pub criteria: Vec<Judged>,
    pub decisions: Vec<Passage>,
    pub follow_ups: Vec<FollowUp>,
}

impl Change {
    fn check(
        check: &mut Check,
        input: &Map<String, Value>,
        expected: &[Criterion],
        remote: &Remote,
    ) -> Option<Self> {
        let mut fields = check.fields(String::new(), input);
        let outcome = fields.required("outcome");
        let pr: Option<Option<PullRequest>> = fields.required("pr");
        match &pr {
            Some(None) if outcome == Some(ChangeOutcome::Completed) => {
                fields.problem("pr", Reason::NoPullRequest);
            }
            Some(Some(pr)) if !remote.has(pr) => {
                fields.problem("pr", Reason::OtherRepository(remote.project().clone()));
            }
            Some(_) | None => {}
        }
        let summary = fields.required("summary");
        let judged = fields.entries("criteria", |check, at, entry| {
            Some(Judged::check(check, at, entry))
        });
        if let Some(judged) = &judged {
            let ids: Vec<_> = judged.iter().flatten().filter_map(|(id, _)| *id).collect();
            for mismatch in mismatches(expected, &ids) {
                fields.problem("criteria", mismatch);
            }
        }
        let decisions = fields.entries("decisions", Check::converted);
        let follow_ups = fields.entries("follow_ups", FollowUp::check);
        Some(Self {
            outcome: outcome?,
            pr: pr?,
            summary: summary?,
            criteria: judged?
                .into_iter()
                .map(|judged| {
                    let (id, verdict) = judged?;
                    Some(Judged {
                        id: id?,
                        verdict: verdict?,
                    })
                })
                .collect::<Option<_>>()?,
            decisions: decisions?.into_iter().collect::<Option<_>>()?,
            follow_ups: follow_ups?.into_iter().collect::<Option<_>>()?,
        })
    }

    pub fn criteria_met(&self) -> usize {
        self.criteria
            .iter()
            .filter(|judged| matches!(judged.verdict, Verdict::Met { .. }))
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeOutcome {
    Completed,
    Rejected,
    Failed,
}

impl Display for ChangeOutcome {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Completed => "completed",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Entry", into = "Entry")]
pub struct Judged {
    pub id: criteria::Id,
    pub verdict: Verdict,
}

impl Judged {
    fn check(
        check: &mut Check,
        at: String,
        entry: &Value,
    ) -> (Option<criteria::Id>, Option<Verdict>) {
        let Some(entry) = check.object(&at, entry) else {
            return (None, None);
        };
        let mut fields = check.fields(at, entry);
        let id = fields.required("id");
        let verdict = match fields.required("met") {
            Some(true) => {
                let evidence = fields.required("evidence");
                evidence.map(|evidence| Verdict::Met { evidence })
            }
            Some(false) => {
                let reason = fields.required("reason");
                reason.map(|reason| Verdict::Unmet { reason })
            }
            None => None,
        };
        (id, verdict)
    }
}

impl TryFrom<Entry> for Judged {
    type Error = Unsupported;

    fn try_from(entry: Entry) -> Result<Self, Self::Error> {
        let verdict = match (entry.met, entry.evidence, entry.reason) {
            (true, Some(evidence), _) => Verdict::Met { evidence },
            (false, _, Some(reason)) => Verdict::Unmet { reason },
            (true, None, _) | (false, _, None) => return Err(Unsupported(entry.id)),
        };
        Ok(Self {
            id: entry.id,
            verdict,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Statement<'a> {
    pub(crate) run: &'a run::Id,
    pub(crate) reported_at: Timestamp,
    pub(crate) criterion: &'a Criterion,
    pub(crate) verdict: &'a Verdict,
}

impl<'a> Statement<'a> {
    pub(crate) fn all_in(
        id: &'a run::Id,
        run: &'a Run,
        reported_at: Timestamp,
        change: &'a Change,
    ) -> impl Iterator<Item = Self> {
        change.criteria.iter().filter_map(move |judged| {
            let mut given = run.criteria.iter();
            Some(Self {
                run: id,
                reported_at,
                criterion: given.find(|criterion| criterion.id == judged.id)?,
                verdict: &judged.verdict,
            })
        })
    }

    pub(crate) fn latest_on_each(
        statements: impl IntoIterator<Item = Self>,
    ) -> BTreeMap<criteria::Id, Self> {
        let mut latest = BTreeMap::new();
        for statement in statements {
            let known = latest.entry(statement.criterion.id).or_insert(statement);
            if (known.reported_at, known.run) < (statement.reported_at, statement.run) {
                *known = statement;
            }
        }
        latest
    }

    pub(crate) fn uncovered(
        criteria: &[Criterion],
        landed: impl IntoIterator<Item = Self>,
    ) -> Vec<Criterion> {
        let landed = landed.into_iter();
        let current = landed.filter(|statement| criteria.contains(statement.criterion));
        let latest = Self::latest_on_each(current);
        let is_covered = |criterion: &Criterion| {
            let latest = latest.get(&criterion.id);
            latest.is_some_and(|latest| matches!(latest.verdict, Verdict::Met { .. }))
        };
        let uncovered = criteria.iter().filter(|criterion| !is_covered(criterion));
        uncovered.cloned().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Met { evidence: Passage },
    Unmet { reason: Passage },
}

#[derive(Debug, Error)]
#[error("{0} has neither evidence that it is met nor a reason why not")]
struct Unsupported(criteria::Id);

#[derive(Serialize, Deserialize)]
struct Entry {
    id: criteria::Id,
    met: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    evidence: Option<Passage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<Passage>,
}

impl From<Judged> for Entry {
    fn from(judged: Judged) -> Self {
        let (met, evidence, reason) = match judged.verdict {
            Verdict::Met { evidence } => (true, Some(evidence), None),
            Verdict::Unmet { reason } => (false, None, Some(reason)),
        };
        Self {
            id: judged.id,
            met,
            evidence,
            reason,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUp {
    pub title: Passage,
    pub why_not_now: Passage,
}

impl FollowUp {
    fn check(check: &mut Check, at: String, entry: &Value) -> Option<Self> {
        let entry = check.object(&at, entry)?;
        let mut fields = check.fields(at, entry);
        let (title, why_not_now) = (fields.required("title"), fields.required("why_not_now"));
        Some(Self {
            title: title?,
            why_not_now: why_not_now?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    pub outcome: ProbeOutcome,
    pub answer: Passage,
    pub evidence: Passage,
    pub recommendation: Passage,
}

impl Probe {
    fn check(check: &mut Check, input: &Map<String, Value>) -> Option<Self> {
        let mut fields = check.fields(String::new(), input);
        let outcome = fields.required("outcome");
        let [answer, evidence, recommendation] =
            ["answer", "evidence", "recommendation"].map(|name| fields.required(name));
        Some(Self {
            outcome: outcome?,
            answer: answer?,
            evidence: evidence?,
            recommendation: recommendation?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeOutcome {
    Answered,
    Failed,
}

impl Display for ProbeOutcome {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Answered => "answered",
            Self::Failed => "failed",
        })
    }
}

#[derive(Debug, PartialEq, Eq, Error)]
#[error("{}", .0.iter().map(|problem| format!("\n- {problem}")).collect::<String>())]
pub struct Problems(Vec<Problem>);

impl Problems {
    pub fn list(&self) -> &[Problem] {
        &self.0
    }
}

#[derive(Debug, PartialEq, Eq, Error)]
#[error("{at}: {reason}")]
pub struct Problem {
    at: String,
    reason: Reason,
}

#[derive(Debug, PartialEq, Eq, Error)]
enum Reason {
    #[error("is missing")]
    Missing,
    #[error("{0}")]
    Invalid(String),
    #[error("must name the pull request when the outcome is `completed`")]
    NoPullRequest,
    #[error("must be a pull request of {0}, the repository of this run")]
    OtherRepository(Project),
    #[error("{0} is missing")]
    CriterionMissing(criteria::Id),
    #[error("{0} is not a criterion of this run")]
    CriterionUnknown(criteria::Id),
    #[error("{0} is there more than once")]
    CriterionRepeated(criteria::Id),
}

fn mismatches(expected: &[Criterion], reported: &[criteria::Id]) -> Vec<Reason> {
    let expected: BTreeSet<_> = expected.iter().map(|criterion| criterion.id).collect();
    let mut seen = BTreeSet::new();
    let repeated: BTreeSet<_> = reported.iter().filter(|id| !seen.insert(**id)).collect();
    let missing = expected.difference(&seen).copied();
    let unknown = seen.difference(&expected).copied();
    missing
        .map(Reason::CriterionMissing)
        .chain(unknown.map(Reason::CriterionUnknown))
        .chain(repeated.into_iter().copied().map(Reason::CriterionRepeated))
        .collect()
}

#[derive(Debug, Default)]
struct Check {
    problems: Vec<Problem>,
    ignored: Vec<String>,
}

impl Check {
    fn fields<'a>(&'a mut self, at: String, given: &'a Map<String, Value>) -> Fields<'a> {
        Fields {
            check: self,
            at,
            given,
            read: BTreeSet::new(),
        }
    }

    fn converted<T: DeserializeOwned>(&mut self, at: String, value: &Value) -> Option<T> {
        match T::deserialize(value) {
            Ok(converted) => Some(converted),
            Err(error) => {
                let reason = Reason::Invalid(error.to_string());
                self.problems.push(Problem { at, reason });
                None
            }
        }
    }

    fn object<'a>(&mut self, at: &str, value: &'a Value) -> Option<&'a Map<String, Value>> {
        if value.is_object() {
            return value.as_object();
        }
        self.converted::<Map<String, Value>>(at.to_owned(), value);
        None
    }
}

struct Fields<'a> {
    check: &'a mut Check,
    at: String,
    given: &'a Map<String, Value>,
    read: BTreeSet<&'static str>,
}

impl Fields<'_> {
    fn required<T: DeserializeOwned>(&mut self, name: &'static str) -> Option<T> {
        self.read.insert(name);
        match self.given.get(name) {
            Some(value) => self.check.converted(self.path(name), value),
            None => {
                self.problem(name, Reason::Missing);
                None
            }
        }
    }

    fn entries<T>(
        &mut self,
        name: &'static str,
        read: impl Fn(&mut Check, String, &Value) -> Option<T>,
    ) -> Option<Vec<Option<T>>> {
        let values: Vec<Value> = self.required(name)?;
        let path = self.path(name);
        let entries = values.iter().enumerate();
        Some(
            entries
                .map(|(index, value)| read(self.check, format!("{path}[{index}]"), value))
                .collect(),
        )
    }

    fn problem(&mut self, name: &str, reason: Reason) {
        let at = self.path(name);
        self.check.problems.push(Problem { at, reason });
    }

    fn path(&self, name: &str) -> String {
        match self.at.as_str() {
            "" => name.to_owned(),
            at => format!("{at}.{name}"),
        }
    }
}

impl Drop for Fields<'_> {
    fn drop(&mut self) {
        let given = self.given.keys();
        let unread = given.filter(|name| !self.read.contains(name.as_str()));
        let unread: Vec<_> = unread.map(|name| self.path(name)).collect();
        self.check.ignored.extend(unread);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::domain::host;

    fn run(kind: Kind, criteria: &[&str]) -> Run {
        Run {
            kind,
            ticket_kind: None,
            repository: "site".parse().unwrap(),
            host: host::Name::Local,
            branch: "t-7k2m-01".parse().unwrap(),
            base_commit: "1e36698bc421c0d3fcce19d287afb10c4cef5397".parse().unwrap(),
            criteria: criteria
                .iter()
                .map(|id| Criterion {
                    id: id.parse().unwrap(),
                    text: "It works".parse().unwrap(),
                })
                .collect(),
            criteria_chosen: false,
            dispatched_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            continues: None,
            worker: None,
            accepted: None,
            end: None,
        }
    }

    #[test]
    fn a_criterion_goes_by_its_latest_report_and_not_by_its_latest_run() {
        let runs: [run::Id; 2] = ["t-7k2m-01", "t-7k2m-02"].map(|id| id.parse().unwrap());
        let criteria = ["c1", "c2"].map(|id| Criterion {
            id: id.parse().unwrap(),
            text: "It works".parse().unwrap(),
        });
        let verdict = Verdict::Met {
            evidence: "A test".parse().unwrap(),
        };
        let [early, late] = ["2026-12-28T10:00:00Z", "2026-12-28T11:00:00Z"]
            .map(|time| time.parse::<Timestamp>().unwrap());
        let statement = |run, reported_at, criterion| Statement {
            run,
            reported_at,
            criterion,
            verdict: &verdict,
        };
        let latest = Statement::latest_on_each([
            statement(&runs[0], late, &criteria[0]),
            statement(&runs[1], early, &criteria[0]),
            statement(&runs[1], late, &criteria[1]),
            statement(&runs[0], late, &criteria[1]),
        ]);
        let latest: Vec<_> = latest.values().map(|latest| latest.run).collect();
        assert_eq!(latest, [&runs[0], &runs[1]]);
    }

    #[test]
    fn a_criterion_is_covered_by_the_latest_report_on_its_current_wording() {
        let worded = |text: &str| Criterion {
            id: "c1".parse().unwrap(),
            text: text.parse().unwrap(),
        };
        let [before, now] = ["It works", "It works offline"].map(worded);
        let met = Verdict::Met {
            evidence: "A test".parse().unwrap(),
        };
        let unmet = Verdict::Unmet {
            reason: "No time".parse().unwrap(),
        };
        let run = "t-7k2m-01".parse().unwrap();
        for (said, is_covered) in [
            (&[][..], false),
            (&[(&now, &met)], true),
            (&[(&before, &met)], false),
            (&[(&now, &met), (&now, &unmet)], false),
            (&[(&now, &unmet), (&now, &met)], true),
            (&[(&now, &met), (&before, &unmet)], true),
        ] {
            let times = (0..).map(|second| Timestamp::from_second(second).unwrap());
            let statements = said.iter().zip(times);
            let statements = statements.map(|(&(criterion, verdict), reported_at)| Statement {
                run: &run,
                reported_at,
                criterion,
                verdict,
            });
            let uncovered = Statement::uncovered(std::slice::from_ref(&now), statements);
            assert_eq!(uncovered.is_empty(), is_covered, "{said:?}");
        }
    }

    #[derive(Deserialize)]
    struct Contract {
        reports: Vec<Sample>,
    }

    #[derive(Deserialize)]
    struct Sample {
        kind: Kind,
        criteria: Vec<String>,
        input: Value,
    }

    fn samples() -> Vec<Sample> {
        let contract = include_str!("../../../../plugin/contract.json");
        let Contract { reports } = serde_json::from_str(contract).unwrap();
        reports
    }

    fn change() -> Value {
        json!({
            "outcome": "completed",
            "pr": "https://github.com/me/site/pull/41",
            "summary": "Done",
            "criteria": [
                {"id": "c1", "met": true, "evidence": "A test"},
                {"id": "c3", "met": false, "reason": "No time"},
            ],
            "decisions": ["Kept it small"],
            "follow_ups": [{"title": "Icons", "why_not_now": "They need a designer"}],
        })
    }

    fn probe() -> Value {
        json!({"outcome": "answered", "answer": "Yes", "evidence": "I ran it", "recommendation": "Build it"})
    }

    fn check(kind: Kind, input: &Value) -> Result<Checked, Problems> {
        check_in(&run(kind, &["c1", "c3"]), input)
    }

    fn check_in(run: &Run, input: &Value) -> Result<Checked, Problems> {
        let remote = "git@github.com:me/site.git".parse().unwrap();
        Findings::check(input.as_object().unwrap(), run, &remote)
    }

    fn problems(kind: Kind, input: &Value) -> Vec<String> {
        let Problems(problems) = check(kind, input).unwrap_err();
        problems.iter().map(ToString::to_string).collect()
    }

    fn with(mut report: Value, field: &str, value: Value) -> Value {
        *report.pointer_mut(field).unwrap() = value;
        report
    }

    #[test]
    fn a_report_that_the_plugin_accepts_is_kept_as_it_was_given() {
        let samples = samples();
        assert!(!samples.is_empty());
        for Sample {
            kind,
            criteria,
            input,
        } in samples
        {
            let criteria: Vec<_> = criteria.iter().map(String::as_str).collect();
            let Checked { findings, ignored } = check_in(&run(kind, &criteria), &input).unwrap();
            assert_eq!(serde_json::to_value(&findings).unwrap(), input);
            assert!(ignored.is_empty(), "{ignored:?}");
            let reported_at = "2026-12-28T17:13:58.898Z".parse().unwrap();
            let report = Report {
                reported_at,
                findings,
            };
            let written = serde_json::to_vec(&report).unwrap();
            assert_eq!(Report::parse(kind, &written).unwrap(), report);
        }
    }

    #[test]
    fn every_field_is_required() {
        for (kind, complete) in [(Kind::Change, change()), (Kind::Probe, probe())] {
            for field in complete.as_object().unwrap().keys() {
                let mut report = complete.clone();
                report.as_object_mut().unwrap().remove(field);
                assert_eq!(problems(kind, &report), [format!("{field}: is missing")]);
            }
            let none = problems(kind, &json!({}));
            assert_eq!(none.len(), complete.as_object().unwrap().len());
        }
    }

    #[test]
    fn a_pull_request_is_of_the_repository_and_only_a_completed_change_needs_one() {
        let elsewhere = "https://github.com/me/other/pull/41";
        for (outcome, pr, expected) in [
            ("completed", json!(null), "must name the pull request"),
            ("completed", json!(elsewhere), "of me/site"),
            ("failed", json!(elsewhere), "of me/site"),
            ("rejected", json!("later"), "the address of a pull request"),
        ] {
            let report = with(change(), "/outcome", json!(outcome));
            let found = problems(Kind::Change, &with(report, "/pr", pr));
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].starts_with("pr: ") && found[0].contains(expected));
        }
    }

    #[test]
    fn every_problem_is_named_at_once() {
        let report = json!({
            "outcome": "done",
            "pr": 41,
            "summary": " ",
            "criteria": [
                {"id": "c1", "met": true, "reason": "x"},
                {"id": "c1", "met": false},
                {"id": "c9", "met": "yes"},
                {"id": "first", "met": true, "evidence": ""},
                "c3",
            ],
            "decisions": ["", "Fine"],
            "follow_ups": [{"title": "Icons"}],
        });
        let found = problems(Kind::Change, &report);
        let places: Vec<_> = found
            .iter()
            .map(|problem| problem.split(':').next().unwrap())
            .collect();
        assert_eq!(
            places,
            [
                "outcome",
                "pr",
                "summary",
                "criteria[0].evidence",
                "criteria[1].reason",
                "criteria[2].met",
                "criteria[3].id",
                "criteria[3].evidence",
                "criteria[4]",
                "criteria",
                "criteria",
                "criteria",
                "decisions[0]",
                "follow_ups[0].why_not_now",
            ],
            "{found:#?}"
        );
        for mismatch in ["c3 is missing", "c9 is not a", "c1 is there more"] {
            assert!(found.iter().any(|problem| problem.contains(mismatch)));
        }
    }

    #[test]
    fn unknown_and_needless_fields_are_ignored_and_named() {
        let mut report = change();
        report["mood"] = json!("good");
        report["criteria"][0]["reason"] = json!("x");
        report["criteria"][1]["sure"] = json!(true);
        report["follow_ups"][0]["size"] = json!(3);
        let Checked { findings, ignored } = check(Kind::Change, &report).unwrap();
        assert_eq!(serde_json::to_value(findings).unwrap(), change());
        assert_eq!(
            ignored,
            [
                "criteria[0].reason",
                "criteria[1].sure",
                "follow_ups[0].size",
                "mood",
            ]
        );
    }
}
