use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use thiserror::Error;

use crate::domain::thread::Id;

const PROGRAM: &str = "paseo";
const PATIENCE: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(5);
const AGENT_NOT_FOUND: &str = "AGENT_NOT_FOUND";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Live,
    Gone,
}

impl Presence {
    pub(crate) fn of(agent: &Id) -> Result<Self, Error> {
        let answer = Answer::to(&["inspect", agent.as_str(), "--json"])?;
        Self::read(agent, &answer)
    }

    fn read(agent: &Id, answer: &Answer) -> Result<Self, Error> {
        if answer.status.success() {
            let inspected: Inspected =
                serde_json::from_slice(&answer.stdout).map_err(Error::Unexpected)?;
            return match inspected {
                Inspected { id, .. } if id != agent.as_str() => Err(Error::OtherAgent(id)),
                Inspected { archived: true, .. } => Ok(Self::Gone),
                Inspected {
                    archived: false, ..
                } => Ok(Self::Live),
            };
        }
        let Refusal { error } =
            serde_json::from_slice(&answer.stderr).map_err(Error::Unexpected)?;
        match error.code.as_str() {
            AGENT_NOT_FOUND => Ok(Self::Gone),
            _ => Err(Error::Refused {
                code: error.code,
                message: error.message,
            }),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Inspected {
    id: String,
    archived: bool,
}

#[derive(Deserialize)]
struct Refusal {
    error: RefusalReason,
}

#[derive(Deserialize)]
struct RefusalReason {
    code: String,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("paseo was not asked")]
    NotAsked,
    #[error("could not run paseo: {0}")]
    Run(#[from] io::Error),
    #[error("paseo did not answer within {} seconds", PATIENCE.as_secs())]
    TimedOut,
    #[error("paseo reported {code}: {message}")]
    Refused { code: String, message: String },
    #[error("paseo gave an unexpected answer: {0}")]
    Unexpected(serde_json::Error),
    #[error("paseo answered about another agent, {0}")]
    OtherAgent(String),
}

#[derive(Debug)]
struct Answer {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Answer {
    fn to(args: &[&str]) -> Result<Self, Error> {
        let deadline = Instant::now() + PATIENCE;
        let mut child = Command::new(PROGRAM)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let answer = Self::before(deadline, &mut child);
        if answer.is_err() {
            child.kill().ok();
            child.wait().ok();
        }
        answer
    }

    fn before(deadline: Instant, child: &mut Child) -> Result<Self, Error> {
        let stdout = child.stdout.take().map(read_in_background);
        let stderr = child.stderr.take().map(read_in_background);
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                return Err(Error::TimedOut);
            }
            thread::sleep(POLL_INTERVAL);
        };
        let received = |output: Option<Receiver<io::Result<Vec<u8>>>>| match output {
            Some(output) => {
                let left = deadline.saturating_duration_since(Instant::now());
                let content = output.recv_timeout(left).map_err(|_| Error::TimedOut)?;
                Ok::<_, Error>(content?)
            }
            None => Ok(Vec::new()),
        };
        Ok(Self {
            status,
            stdout: received(stdout)?,
            stderr: received(stderr)?,
        })
    }
}

fn read_in_background(mut stream: impl Read + Send + 'static) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut content = Vec::new();
        let read = stream.read_to_end(&mut content).map(|_| content);
        sender.send(read).ok();
    });
    receiver
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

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
