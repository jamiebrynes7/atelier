pub mod chat;
pub(crate) mod inspect;
pub mod plugin;
pub mod presence;
pub(crate) mod provider;
pub(crate) mod workspace;

use std::io::{self, Read};
use std::panic;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

const PROGRAM: &str = "paseo";
pub(crate) const PATIENCE: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(5);
const CALLER: &str = "PASEO_AGENT_ID";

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
    #[error("paseo did not answer within {} seconds", .0.as_secs())]
    TimedOut(Duration),
    #[error("paseo reported {code}: {message}")]
    Refused { code: String, message: String },
    #[error("paseo gave an unexpected answer: {0}")]
    Unexpected(serde_json::Error),
    #[error("paseo failed: {0}")]
    Failed(String),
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
    fn to(args: &[&str], patience: Duration) -> Result<Self, Error> {
        let started = Instant::now();
        let mut child = Command::new(PROGRAM)
            .args(args)
            .env_remove(CALLER)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let answer = Self::within(patience, started, &mut child);
        if answer.is_err() {
            child.kill().ok();
            child.wait().ok();
        }
        answer
    }

    fn within(patience: Duration, started: Instant, child: &mut Child) -> Result<Self, Error> {
        let stdout = child.stdout.take().map(read_in_background);
        let stderr = child.stderr.take().map(read_in_background);
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if started.elapsed() >= patience {
                return Err(Error::TimedOut(patience));
            }
            thread::sleep(POLL_INTERVAL);
        };
        let received = |output: Option<Receiver<io::Result<Vec<u8>>>>| match output {
            Some(output) => {
                let left = patience.saturating_sub(started.elapsed());
                let content = output
                    .recv_timeout(left)
                    .map_err(|_| Error::TimedOut(patience))?;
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

    fn read<T: DeserializeOwned>(&self) -> Result<T, Error> {
        if self.status.success() {
            return serde_json::from_slice(&self.stdout).map_err(Error::Unexpected);
        }
        let progress = self
            .stderr
            .split_inclusive(|&byte| byte == b'\n')
            .take_while(|line| !line.starts_with(b"{"))
            .map(<[u8]>::len)
            .sum();
        let Refusal { error } =
            serde_json::from_slice(&self.stderr[progress..]).map_err(|unexpected| {
                match String::from_utf8_lossy(&self.stderr).lines().next() {
                    Some(line) if progress == self.stderr.len() => Error::Failed(line.to_owned()),
                    Some(_) | None => Error::Unexpected(unexpected),
                }
            })?;
        Err(Error::Refused {
            code: error.code,
            message: error.message,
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

pub(crate) fn ask_each<T: Send, A: Send>(about: Vec<T>, ask: impl Fn(T) -> A + Sync) -> Vec<A> {
    let ask = &ask;
    thread::scope(|scope| {
        let asking: Vec<_> = about
            .into_iter()
            .map(|about| scope.spawn(move || ask(about)))
            .collect();
        asking
            .into_iter()
            .map(|asked| {
                asked
                    .join()
                    .unwrap_or_else(|panic| panic::resume_unwind(panic))
            })
            .collect()
    })
}
