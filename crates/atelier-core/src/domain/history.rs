use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::domain::passage::Passage;
use crate::domain::report::{ChangeOutcome, Findings};
use crate::domain::{agent, host, repository, run, ticket};

const CREATED: &str = "created";
const IMPORTED: &str = "imported";
const STATUS_CHANGED: &str = "status_changed";
const LEASED: &str = "leased";
const RELEASED: &str = "released";
const RUN_STARTED: &str = "run_started";
const REPORTED: &str = "reported";
const ANSWERED: &str = "answered";
const RUN_ENDED: &str = "run_ended";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Record", into = "Record")]
pub struct Event {
    pub time: Timestamp,
    pub kind: Kind,
}

impl Event {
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
                _ => Kind::Unknown {
                    name: record.kind,
                    details: record.details,
                },
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Created,
    Imported(Import),
    StatusChanged(StatusChange),
    Leased(Holder),
    Released(Holder),
    RunStarted(RunStart),
    Reported(ChangeReported),
    Answered(ProbeAnswered),
    RunEnded(RunEnd),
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
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Created => CREATED,
            Self::Imported(_) => IMPORTED,
            Self::StatusChanged(_) => STATUS_CHANGED,
            Self::Leased(_) => LEASED,
            Self::Released(_) => RELEASED,
            Self::RunStarted(_) => RUN_STARTED,
            Self::Reported(_) => REPORTED,
            Self::Answered(_) => ANSWERED,
            Self::RunEnded(_) => RUN_ENDED,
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
pub struct RunStart {
    pub run: run::Id,
    pub run_kind: run::Kind,
    pub repository: repository::Name,
    pub host: host::Name,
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
            Kind::RunStarted(RunStart {
                run,
                run_kind,
                repository,
                host,
            }) => Map::from_iter([
                ("run".to_owned(), run.to_string().into()),
                ("run_kind".to_owned(), run_kind.to_string().into()),
                ("repository".to_owned(), repository.to_string().into()),
                ("host".to_owned(), host.to_string().into()),
            ]),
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
    fn the_start_and_end_of_a_run_survive_a_round_trip() {
        for details in [
            r#""kind":"run_started","host":"local","repository":"site","run":"t-a-01","run_kind":"probe""#,
            r#""kind":"reported","met":2,"outcome":"completed","run":"t-a-01","total":3"#,
            r#""kind":"answered","answer":"Yes\nBut slowly","run":"t-a-01""#,
            r#""kind":"run_ended","outcome":"failed","run":"t-a-01""#,
        ] {
            let line = format!(r#"{{"time":"2026-12-28T10:00:00Z",{details}}}"#);
            assert!(!matches!(event(&line).kind, Kind::Unknown { .. }));
            assert_eq!(serde_json::to_string(&event(&line)).unwrap(), line);
            let damaged = line.replace(r#","run":"t-a-01""#, "");
            assert!(serde_json::from_str::<Event>(&damaged).is_err());
        }
    }
}
