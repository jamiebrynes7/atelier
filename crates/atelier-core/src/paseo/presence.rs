use std::collections::{BTreeMap, BTreeSet};
use std::panic;
use std::thread;

use serde::Deserialize;

use crate::domain::agent::Id;
use crate::paseo::{Answer, Error, PATIENCE};

const AGENT_NOT_FOUND: &str = "AGENT_NOT_FOUND";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Live,
    Gone,
}

impl Presence {
    pub(crate) fn of(agent: &Id) -> Result<Self, Error> {
        let answer = Answer::to(&["inspect", agent.as_str(), "--json"], PATIENCE)?;
        Self::read(agent, &answer)
    }

    pub(crate) fn of_each(agents: BTreeSet<&Id>) -> BTreeMap<Id, Result<Self, Error>> {
        thread::scope(|scope| {
            let asking: Vec<_> = agents
                .into_iter()
                .map(|agent| (agent, scope.spawn(|| Self::of(agent))))
                .collect();
            asking
                .into_iter()
                .map(|(agent, presence)| {
                    let presence = presence
                        .join()
                        .unwrap_or_else(|panic| panic::resume_unwind(panic));
                    (agent.clone(), presence)
                })
                .collect()
        })
    }

    fn read(agent: &Id, answer: &Answer) -> Result<Self, Error> {
        match answer.read() {
            Ok(Inspected { id, .. }) if id != agent.as_str() => Err(Error::OtherAgent(id)),
            Ok(Inspected { archived: true, .. }) => Ok(Self::Gone),
            Ok(Inspected {
                archived: false, ..
            }) => Ok(Self::Live),
            Err(Error::Refused { code, .. }) if code == AGENT_NOT_FOUND => Ok(Self::Gone),
            Err(error) => Err(error),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Inspected {
    id: String,
    archived: bool,
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    use super::*;

    const AGENT: &str = "9a41f4ab-21ec-4eee-b0b1-63dd7261e336";

    fn read(exit_code: i32, stdout: &str, stderr: &str) -> Result<Presence, Error> {
        let answer = Answer {
            status: ExitStatus::from_raw(exit_code << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        };
        Presence::read(&AGENT.parse().unwrap(), &answer)
    }

    fn inspected(id: &str, status: &str, archived: bool) -> String {
        format!(r#"{{"Id":"{id}","Status":"{status}","Archived":{archived}}}"#)
    }

    fn refused(code: &str) -> Result<Presence, Error> {
        let stderr = format!(r#"{{"error":{{"code":"{code}","message":"No"}}}}"#);
        read(1, "", &stderr)
    }

    #[test]
    fn only_an_archived_agent_is_gone_whatever_its_status() {
        for status in ["running", "idle", "closed", "new to us"] {
            let live = read(0, &inspected(AGENT, status, false), "");
            assert_eq!(live.unwrap(), Presence::Live);
            let gone = read(0, &inspected(AGENT, status, true), "");
            assert_eq!(gone.unwrap(), Presence::Gone);
        }
    }

    #[test]
    fn only_one_refusal_means_that_an_agent_is_gone() {
        assert_eq!(refused(AGENT_NOT_FOUND).unwrap(), Presence::Gone);
        for code in ["DAEMON_UNREACHABLE", "TARGET_AMBIGUOUS", ""] {
            assert!(matches!(refused(code), Err(Error::Refused { .. })));
        }
    }

    #[test]
    fn a_refusal_is_found_after_lines_of_progress() {
        let stderr = "Using workspace wks_1\n{\n\"error\":{\"code\":\"AGENT_NOT_FOUND\"}}\n";
        assert_eq!(read(1, "", stderr).unwrap(), Presence::Gone);
    }

    #[test]
    fn an_answer_that_is_not_understood_proves_nothing() {
        let other = AGENT.replace('9', "8");
        let not_found = r#"{"error":{"code":"AGENT_NOT_FOUND"}}"#;
        for (exit_code, stdout, stderr) in [
            (0, "", ""),
            (0, "[]", ""),
            (0, r#"{"Status":"closed"}"#, ""),
            (0, "", not_found),
            (0, &inspected(&other, "closed", true), ""),
            (1, "", ""),
            (1, "", "Agent not found"),
            (1, not_found, ""),
            (1, &inspected(AGENT, "closed", true), ""),
        ] {
            let answer = read(exit_code, stdout, stderr);
            assert!(answer.is_err(), "{stdout:?} {stderr:?}: {answer:?}");
        }
    }
}
