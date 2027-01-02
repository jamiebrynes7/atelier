use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};

use crate::domain::continuation::Cause;
use crate::domain::passage::Passage;
use crate::domain::report::{ChangeOutcome, Findings};
use crate::domain::request::{Ask, Link, Need};
use crate::domain::{agent, host, repository, request, run, ticket};

const CREATED: &str = "created";
const IMPORTED: &str = "imported";
const STATUS_CHANGED: &str = "status_changed";
const LEASED: &str = "leased";
const RELEASED: &str = "released";
const HANDED_OVER: &str = "handed_over";
const RUN_STARTED: &str = "run_started";
const REPORTED: &str = "reported";
const ANSWERED: &str = "answered";
const RUN_ENDED: &str = "run_ended";
const REQUEST_OPENED: &str = "request_opened";
const REQUEST_CLOSED: &str = "request_closed";
const WORKER_FAILED: &str = "worker_failed";
const WORKER_STOPPED: &str = "worker_stopped";
const PR_OPENED: &str = "pr_opened";
const PR_MERGED: &str = "pr_merged";
const PR_CLOSED: &str = "pr_closed";
const CI_PASSED: &str = "ci_passed";
const CI_FAILED: &str = "ci_failed";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Record", into = "Record")]
pub struct Event {
    pub time: Timestamp,
    pub kind: Kind,
}

impl Event {
    pub(crate) fn key(&self) -> Key {
        Key {
            kind: self.kind.to_string(),
            run: self.kind.run().cloned(),
            time: self.time,
        }
    }

    pub(crate) fn is_in(&self, events: &[Self]) -> bool {
        events.iter().any(|event| event.key() == self.key())
    }

    pub(crate) fn status_changed(
        time: Timestamp,
        from: ticket::Status,
        to: ticket::Status,
    ) -> Self {
        Self {
            time,
            kind: Kind::StatusChanged(StatusChange { from, to }),
        }
    }
}

impl TryFrom<Record> for Event {
    type Error = serde_json::Error;

    fn try_from(record: Record) -> Result<Self, Self::Error> {
        Ok(Self {
            time: record.time,
            kind: match record.kind.as_str() {
                CREATED => Kind::Created,
                IMPORTED => Kind::Imported(Import::deserialize(Value::Object(record.details))?),
                STATUS_CHANGED => {
                    Kind::StatusChanged(StatusChange::deserialize(Value::Object(record.details))?)
                }
                LEASED => Kind::Leased(Holder::deserialize(Value::Object(record.details))?),
                RELEASED => Kind::Released(Holder::deserialize(Value::Object(record.details))?),
                HANDED_OVER => {
                    Kind::HandedOver(Transfer::deserialize(Value::Object(record.details))?)
                }
                RUN_STARTED => {
                    Kind::RunStarted(RunStart::deserialize(Value::Object(record.details))?)
                }
                REPORTED => {
                    Kind::Reported(ChangeReported::deserialize(Value::Object(record.details))?)
                }
                ANSWERED => {
                    Kind::Answered(ProbeAnswered::deserialize(Value::Object(record.details))?)
                }
                RUN_ENDED => Kind::RunEnded(RunEnd::deserialize(Value::Object(record.details))?),
                REQUEST_OPENED => {
                    Kind::RequestOpened(Requested::deserialize(Value::Object(record.details))?)
                }
                REQUEST_CLOSED => {
                    Kind::RequestClosed(Requested::deserialize(Value::Object(record.details))?)
                }
                WORKER_FAILED => {
                    Kind::WorkerFailed(WorkerOf::deserialize(Value::Object(record.details))?)
                }
                WORKER_STOPPED => {
                    Kind::WorkerStopped(WorkerOf::deserialize(Value::Object(record.details))?)
                }
                PR_OPENED => Kind::PrOpened(Proposal::deserialize(Value::Object(record.details))?),
                PR_MERGED => Kind::PrMerged(Proposal::deserialize(Value::Object(record.details))?),
                PR_CLOSED => Kind::PrClosed(Proposal::deserialize(Value::Object(record.details))?),
                CI_PASSED => Kind::CiPassed(CiResult::deserialize(Value::Object(record.details))?),
                CI_FAILED => Kind::CiFailed(CiResult::deserialize(Value::Object(record.details))?),
                _ => Kind::Unknown {
                    name: record.kind,
                    details: record.details,
                },
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Key {
    kind: String,
    pub(crate) run: Option<run::Id>,
    time: Timestamp,
}

pub(crate) fn last_holder(events: &[Event]) -> Option<&agent::Id> {
    let mut newest_first = events.iter().rev();
    newest_first.find_map(|event| match &event.kind {
        Kind::Released(_) => Some(None),
        kind => kind.new_holder().map(Some),
    })?
}

#[derive(Debug)]
pub(crate) struct Closing {
    pub(crate) at: Timestamp,
    pub(crate) status: ticket::Status,
    pub(crate) holder: Option<agent::Id>,
}

impl Closing {
    pub(crate) fn last_in(events: &[Event]) -> Option<Self> {
        let (index, at, status) =
            events
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, event)| match event.kind {
                    Kind::StatusChanged(StatusChange { to, .. }) => Some((index, event.time, to)),
                    _ => None,
                })?;
        let holder = || {
            events[index..].iter().find_map(|event| match &event.kind {
                Kind::Released(Holder { thread }) => Some(thread.clone()),
                _ => None,
            })
        };
        status.is_closed().then(|| Self {
            at,
            status,
            holder: holder(),
        })
    }
}

pub(crate) fn landed_since_approval(events: &[Event]) -> BTreeSet<&run::Id> {
    let approval = StatusChange {
        from: ticket::Status::Draft,
        to: ticket::Status::Ready,
    };
    let approved = events
        .iter()
        .rposition(|event| event.kind == Kind::StatusChanged(approval));
    let since = &events[approved.unwrap_or_default()..];
    let landed = since.iter().filter_map(|event| match &event.kind {
        Kind::RunEnded(RunEnd { run, outcome }) if *outcome == run::Outcome::Landed => Some(run),
        _ => None,
    });
    landed.collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Created,
    Imported(Import),
    StatusChanged(StatusChange),
    Leased(Holder),
    Released(Holder),
    HandedOver(Transfer),
    RunStarted(RunStart),
    Reported(ChangeReported),
    Answered(ProbeAnswered),
    RunEnded(RunEnd),
    RequestOpened(Requested),
    RequestClosed(Requested),
    WorkerFailed(WorkerOf),
    WorkerStopped(WorkerOf),
    PrOpened(Proposal),
    PrMerged(Proposal),
    PrClosed(Proposal),
    CiPassed(CiResult),
    CiFailed(CiResult),
    Unknown {
        name: String,
        details: Map<String, Value>,
    },
}

impl Kind {
    pub(crate) fn of_report(run: &run::Id, findings: &Findings) -> Self {
        let run = run.clone();
        match findings {
            Findings::Change(change) => Self::Reported(ChangeReported {
                run,
                outcome: change.outcome,
                met: change.criteria_met(),
                total: change.criteria.len(),
            }),
            Findings::Probe(probe) => Self::Answered(ProbeAnswered {
                run,
                answer: probe.answer.clone(),
            }),
        }
    }

    pub(crate) fn is_trouble(&self) -> bool {
        matches!(self, Self::WorkerFailed(_) | Self::WorkerStopped(_))
    }

    pub(crate) fn new_holder(&self) -> Option<&agent::Id> {
        match self {
            Self::Leased(Holder { thread }) | Self::HandedOver(Transfer { to: thread, .. }) => {
                Some(thread)
            }
            _ => None,
        }
    }

    pub(crate) fn names_holder(&self, thread: &agent::Id) -> bool {
        match self {
            Self::Leased(holder) | Self::Released(holder) => holder.thread == *thread,
            Self::HandedOver(Transfer { from, to }) => [from, to].contains(&thread),
            _ => false,
        }
    }

    pub fn run(&self) -> Option<&run::Id> {
        match self {
            Self::RunStarted(RunStart { run, .. })
            | Self::Reported(ChangeReported { run, .. })
            | Self::Answered(ProbeAnswered { run, .. })
            | Self::RunEnded(RunEnd { run, .. })
            | Self::RequestOpened(Requested { run, .. })
            | Self::RequestClosed(Requested { run, .. })
            | Self::WorkerFailed(WorkerOf { run })
            | Self::WorkerStopped(WorkerOf { run })
            | Self::PrOpened(Proposal { run, .. })
            | Self::PrMerged(Proposal { run, .. })
            | Self::PrClosed(Proposal { run, .. })
            | Self::CiPassed(CiResult { run, .. })
            | Self::CiFailed(CiResult { run, .. }) => Some(run),
            Self::Created
            | Self::Imported(_)
            | Self::StatusChanged(_)
            | Self::Leased(_)
            | Self::Released(_)
            | Self::HandedOver(_)
            | Self::Unknown { .. } => None,
        }
    }
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Created => CREATED,
            Self::Imported(_) => IMPORTED,
            Self::StatusChanged(_) => STATUS_CHANGED,
            Self::Leased(_) => LEASED,
            Self::Released(_) => RELEASED,
            Self::HandedOver(_) => HANDED_OVER,
            Self::RunStarted(_) => RUN_STARTED,
            Self::Reported(_) => REPORTED,
            Self::Answered(_) => ANSWERED,
            Self::RunEnded(_) => RUN_ENDED,
            Self::RequestOpened(_) => REQUEST_OPENED,
            Self::RequestClosed(_) => REQUEST_CLOSED,
            Self::WorkerFailed(_) => WORKER_FAILED,
            Self::WorkerStopped(_) => WORKER_STOPPED,
            Self::PrOpened(_) => PR_OPENED,
            Self::PrMerged(_) => PR_MERGED,
            Self::PrClosed(_) => PR_CLOSED,
            Self::CiPassed(_) => CI_PASSED,
            Self::CiFailed(_) => CI_FAILED,
            Self::Unknown { name, .. } => name,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Import {
    pub repository: repository::Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StatusChange {
    pub from: ticket::Status,
    pub to: ticket::Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Holder {
    pub thread: agent::Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Transfer {
    pub from: agent::Id,
    pub to: agent::Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RunStart {
    pub run: run::Id,
    pub run_kind: run::Kind,
    pub repository: repository::Name,
    pub host: host::Name,
    #[serde(flatten, deserialize_with = "both_or_neither")]
    pub continued: Option<Continued>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Continued {
    pub continues: run::Id,
    pub because: Cause,
}

fn both_or_neither<'de, D: Deserializer<'de>>(given: D) -> Result<Option<Continued>, D::Error> {
    #[derive(Deserialize)]
    struct Given {
        continues: Option<run::Id>,
        because: Option<Cause>,
    }

    let Given { continues, because } = Given::deserialize(given)?;
    match (continues, because) {
        (Some(continues), Some(because)) => Ok(Some(Continued { continues, because })),
        (None, None) => Ok(None),
        _ => Err(D::Error::custom("`continues` and `because` go together")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChangeReported {
    pub run: run::Id,
    pub outcome: ChangeOutcome,
    pub met: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProbeAnswered {
    pub run: run::Id,
    pub answer: Passage,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RunEnd {
    pub run: run::Id,
    pub outcome: run::Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Requested {
    pub run: run::Id,
    pub request: request::Kind,
    pub ask: Ask,
    #[serde(default)]
    pub link: Option<Link>,
}

impl Requested {
    pub(crate) fn by(run: &run::Id, need: Need) -> Self {
        Self {
            run: run.clone(),
            request: need.kind,
            ask: need.ask,
            link: need.link,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorkerOf {
    pub run: run::Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Proposal {
    pub run: run::Id,
    pub pr: repository::PullRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CiResult {
    pub run: run::Id,
    pub pr: repository::PullRequest,
    pub commit: repository::Commit,
    pub link: String,
}

#[derive(Serialize, Deserialize)]
struct Record {
    time: Timestamp,
    kind: String,
    #[serde(flatten)]
    details: Map<String, Value>,
}

impl From<Event> for Record {
    fn from(event: Event) -> Self {
        let kind = event.kind.to_string();
        let details = match event.kind {
            Kind::Created => Map::new(),
            Kind::Imported(Import { repository }) => {
                Map::from_iter([("repository".to_owned(), repository.to_string().into())])
            }
            Kind::StatusChanged(StatusChange { from, to }) => Map::from_iter([
                ("from".to_owned(), from.to_string().into()),
                ("to".to_owned(), to.to_string().into()),
            ]),
            Kind::Leased(Holder { thread }) | Kind::Released(Holder { thread }) => {
                Map::from_iter([("thread".to_owned(), thread.to_string().into())])
            }
            Kind::HandedOver(Transfer { from, to }) => Map::from_iter([
                ("from".to_owned(), from.to_string().into()),
                ("to".to_owned(), to.to_string().into()),
            ]),
            Kind::RunStarted(RunStart {
                run,
                run_kind,
                repository,
                host,
                continued,
            }) => {
                let details = [
                    ("run".to_owned(), run.to_string().into()),
                    ("run_kind".to_owned(), run_kind.to_string().into()),
                    ("repository".to_owned(), repository.to_string().into()),
                    ("host".to_owned(), host.to_string().into()),
                ];
                let continued = continued.map(|Continued { continues, because }| {
                    [
                        ("continues".to_owned(), continues.to_string().into()),
                        ("because".to_owned(), because.to_string().into()),
                    ]
                });
                let continued = continued.into_iter().flatten();
                details.into_iter().chain(continued).collect()
            }
            Kind::Reported(ChangeReported {
                run,
                outcome,
                met,
                total,
            }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("outcome".to_owned(), outcome.to_string().into()),
                ("met".to_owned(), met.into()),
                ("total".to_owned(), total.into()),
            ]),
            Kind::Answered(ProbeAnswered { run, answer }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("answer".to_owned(), answer.to_string().into()),
            ]),
            Kind::RunEnded(RunEnd { run, outcome }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("outcome".to_owned(), outcome.to_string().into()),
            ]),
            Kind::RequestOpened(Requested {
                run,
                request,
                ask,
                link,
            })
            | Kind::RequestClosed(Requested {
                run,
                request,
                ask,
                link,
            }) => {
                let link = link.map(|link| ("link".to_owned(), link.to_string().into()));
                let details = [
                    ("run".to_owned(), run.to_string().into()),
                    ("request".to_owned(), json!(request)),
                    ("ask".to_owned(), ask.to_string().into()),
                ];
                details.into_iter().chain(link).collect()
            }
            Kind::WorkerFailed(WorkerOf { run }) | Kind::WorkerStopped(WorkerOf { run }) => {
                Map::from_iter([("run".to_owned(), run.to_string().into())])
            }
            Kind::PrOpened(Proposal { run, pr })
            | Kind::PrMerged(Proposal { run, pr })
            | Kind::PrClosed(Proposal { run, pr }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("pr".to_owned(), pr.to_string().into()),
            ]),
            Kind::CiPassed(CiResult {
                run,
                pr,
                commit,
                link,
            })
            | Kind::CiFailed(CiResult {
                run,
                pr,
                commit,
                link,
            }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("pr".to_owned(), pr.to_string().into()),
                ("commit".to_owned(), commit.to_string().into()),
                ("link".to_owned(), link.into()),
            ]),
            Kind::Unknown { details, .. } => details,
        };
        Self {
            time: event.time,
            kind,
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(line: &str) -> Event {
        serde_json::from_str(line).unwrap()
    }

    #[test]
    fn an_unknown_kind_keeps_its_details() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"teleported","to":{"host":"moon"}}"#;
        assert_eq!(event(line).kind.to_string(), "teleported");
        assert_eq!(serde_json::to_string(&event(line)).unwrap(), line);
    }

    #[test]
    fn a_change_of_status_survives_a_round_trip_and_needs_both_ends() {
        let line = r#"{"time":"2026-12-28T10:00:00Z","kind":"status_changed","from":"draft","to":"ready"}"#;
        assert_eq!(
            event(line).kind,
            Kind::StatusChanged(StatusChange {
                from: ticket::Status::Draft,
                to: ticket::Status::Ready,
            })
        );
        assert_eq!(serde_json::to_string(&event(line)).unwrap(), line);
        let damaged = line.replace(r#","to":"ready""#, "");
        assert!(serde_json::from_str::<Event>(&damaged).is_err());
    }

    #[test]
    fn a_lease_survives_a_round_trip_and_needs_its_thread() {
        let thread = r#","thread":"9a41f4ab-21ec-4eee-b0b1-63dd7261e336""#;
        for kind in [LEASED, RELEASED] {
            let line = format!(r#"{{"time":"2026-12-28T10:00:00Z","kind":"{kind}"{thread}}}"#);
            assert!(!matches!(event(&line).kind, Kind::Unknown { .. }));
            assert_eq!(serde_json::to_string(&event(&line)).unwrap(), line);
            let damaged = line.replace(thread, "");
            assert!(serde_json::from_str::<Event>(&damaged).is_err());
        }
    }

    #[test]
    fn only_runs_that_landed_since_the_last_approval_count() {
        let at = r#"{"time":"2026-12-28T10:00:00Z","kind""#;
        let status = |from: &str, to: &str| {
            event(&format!(
                r#"{at}:"status_changed","from":"{from}","to":"{to}"}}"#
            ))
        };
        let ended = |number: &str, outcome: &str| {
            event(&format!(
                r#"{at}:"run_ended","run":"t-1-{number}","outcome":"{outcome}"}}"#
            ))
        };
        let landed = |events: &[Event]| -> Vec<String> {
            let landed = landed_since_approval(events);
            landed.into_iter().map(ToString::to_string).collect()
        };
        let mut events = vec![
            ended("01", "landed"),
            ended("02", "failed"),
            status("accepted", "ready"),
        ];
        assert_eq!(landed(&events), ["t-1-01"]);
        events.push(status("draft", "ready"));
        assert_eq!(landed(&events), [""; 0]);
        events.extend([
            ended("03", "landed"),
            status("accepted", "ready"),
            ended("04", "landed"),
        ]);
        assert_eq!(landed(&events), ["t-1-03", "t-1-04"]);
    }

    #[test]
    fn a_closed_ticket_belongs_to_whoever_held_it_at_its_last_closing() {
        let [alice, bob] = [
            "9a41f4ab-21ec-4eee-b0b1-63dd7261e336",
            "335fb2cc-3f0b-4cc3-9901-7c250cb8cbaa",
        ];
        let at = |minute: usize, details: &str| {
            event(&format!(
                r#"{{"time":"2026-12-28T10:0{minute}:00Z","kind":{details}}}"#
            ))
        };
        let status =
            |from: &str, to: &str| format!(r#""status_changed","from":"{from}","to":"{to}""#);
        let released = |thread: &str| format!(r#""released","thread":"{thread}""#);
        let leased = |thread: &str| format!(r#""leased","thread":"{thread}""#);
        let merged = || {
            let pr = "https://github.com/me/site/pull/41";
            format!(r#""pr_merged","pr":"{pr}","run":"t-a-01""#)
        };
        let (done, scrapped) = (status("ready", "done"), status("draft", "scrapped"));
        let reopened = status("done", "draft");
        for (story, expected) in [
            (vec![], None),
            (vec![leased(alice), released(alice)], None),
            (vec![done.clone()], Some((0, None))),
            (
                vec![leased(alice), released(alice), done.clone()],
                Some((2, None)),
            ),
            (
                vec![leased(alice), done.clone(), released(alice)],
                Some((1, Some(alice))),
            ),
            (
                vec![done.clone(), merged(), released(alice)],
                Some((0, Some(alice))),
            ),
            (vec![done.clone(), released(alice), reopened.clone()], None),
            (
                vec![
                    done,
                    released(alice),
                    reopened,
                    leased(bob),
                    scrapped,
                    released(bob),
                ],
                Some((4, Some(bob))),
            ),
        ] {
            let events: Vec<_> = story.iter().enumerate().map(|(n, it)| at(n, it)).collect();
            let found = Closing::last_in(&events).map(|closing| {
                let index = events.iter().position(|event| event.time == closing.at);
                (
                    index.unwrap(),
                    closing.holder.map(|holder| holder.to_string()),
                )
            });
            let expected = expected.map(|(index, holder)| (index, holder.map(str::to_owned)));
            assert_eq!(found, expected, "{story:?}");
        }
    }

    #[test]
    fn a_handover_survives_a_round_trip_and_makes_its_second_thread_the_holder() {
        let [old, new] = [
            "9a41f4ab-21ec-4eee-b0b1-63dd7261e336",
            "335fb2cc-3f0b-4cc3-9901-7c250cb8cbaa",
        ];
        let at = r#"{"time":"2026-12-28T10:00:00Z","kind""#;
        let line = format!(r#"{at}:"handed_over","from":"{old}","to":"{new}"}}"#);
        assert_eq!(serde_json::to_string(&event(&line)).unwrap(), line);
        let leased = format!(r#"{at}:"leased","thread":"{old}"}}"#);
        let mut events = vec![event(&leased), event(&line)];
        assert_eq!(last_holder(&events).unwrap().as_str(), new);
        events.push(event(&format!(r#"{at}:"released","thread":"{new}"}}"#)));
        assert_eq!(last_holder(&events), None);
        for thread in [old, new] {
            let damaged = line.replace(thread, "");
            assert!(serde_json::from_str::<Event>(&damaged).is_err());
        }
    }

    #[test]
    fn the_start_and_end_of_a_run_survive_a_round_trip() {
        for details in [
            r#""kind":"run_started","host":"local","repository":"site","run":"t-a-01","run_kind":"probe""#,
            r#""kind":"run_started","because":"ci","continues":"t-a-01","host":"local","repository":"site","run":"t-a-01","run_kind":"change""#,
            r#""kind":"reported","met":2,"outcome":"completed","run":"t-a-01","total":3"#,
            r#""kind":"answered","answer":"Yes\nBut slowly","run":"t-a-01""#,
            r#""kind":"run_ended","outcome":"failed","run":"t-a-01""#,
            r#""kind":"request_opened","ask":"Look","link":"obelus://session/1","request":"ui_check","run":"t-a-01""#,
            r#""kind":"request_closed","ask":"Which?","request":"question","run":"t-a-01""#,
            r#""kind":"worker_failed","run":"t-a-01""#,
            r#""kind":"worker_stopped","run":"t-a-01""#,
            r#""kind":"pr_opened","pr":"https://github.com/me/site/pull/41","run":"t-a-01""#,
            r#""kind":"pr_merged","pr":"https://github.com/me/site/pull/41","run":"t-a-01""#,
            r#""kind":"pr_closed","pr":"https://github.com/me/site/pull/41","run":"t-a-01""#,
            r#""kind":"ci_passed","commit":"1e36698bc421c0d3fcce19d287afb10c4cef5397","link":"https://github.com/me/site/pull/41/checks","pr":"https://github.com/me/site/pull/41","run":"t-a-01""#,
            r#""kind":"ci_failed","commit":"1e36698bc421c0d3fcce19d287afb10c4cef5397","link":"https://github.com/me/site/runs/1","pr":"https://github.com/me/site/pull/41","run":"t-a-01""#,
        ] {
            let line = format!(r#"{{"time":"2026-12-28T10:00:00Z",{details}}}"#);
            assert!(!matches!(event(&line).kind, Kind::Unknown { .. }));
            assert_eq!(serde_json::to_string(&event(&line)).unwrap(), line);
            let damaged = line.replace(r#","run":"t-a-01""#, "");
            assert!(serde_json::from_str::<Event>(&damaged).is_err());
        }
    }

    #[test]
    fn a_continuation_that_cannot_be_read_is_not_taken_for_a_fresh_start() {
        for damaged in [
            r#""continues":"t-a-01""#,
            r#""because":"ci""#,
            r#""because":"boredom","continues":"t-a-01""#,
        ] {
            let line = format!(
                r#"{{"time":"2026-12-28T10:00:00Z","kind":"run_started",{damaged},"host":"local","repository":"site","run":"t-a-02","run_kind":"change"}}"#
            );
            assert!(serde_json::from_str::<Event>(&line).is_err(), "{line}");
        }
    }
}
