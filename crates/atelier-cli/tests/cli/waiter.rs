use std::env;
use std::io::{self, BufRead, BufReader, Lines, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use atelier_core::clock::{Clock, Moment};
use atelier_core::domain::prompt::Wants;
use atelier_core::studio::Studio;
use atelier_core::studio::waiting::news::{News, What};
use atelier_core::studio::waiting::{End, INTERVAL};
use jiff::{SignedDuration, Timestamp};

use crate::dispatcher::ALICE;
use crate::support::Sandbox;

const STUDIO: &str = "ATELIER_TEST_STUDIO";
const RETURNED: &str = "ATELIER_TEST_RETURNED";
const TIMEOUT: &str = "ATELIER_TEST_TIMEOUT";
const STARTED_AT: &str = "2040-01-01T12:00:00Z";
const SLEEPS: &str = "@ sleeps";
const ENDED: &str = "@ ended";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Printed {
    Fully,
    KilledBefore,
}

pub struct Waiter {
    child: Child,
    steps: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Waiter {
    pub fn start(sandbox: &Sandbox) -> Self {
        Self::start_with(sandbox, Printed::Fully, None)
    }

    pub fn start_with(sandbox: &Sandbox, printed: Printed, timeout: Option<Duration>) -> Self {
        let program = env::current_exe().unwrap();
        let mut command = sandbox.command(program.to_str().unwrap());
        command
            .args(["--ignored", "--exact", "--nocapture"])
            .arg("waiter::wait_as_a_child_process")
            .env(STUDIO, sandbox.path(""))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if printed == Printed::Fully {
            command.env(RETURNED, "yes");
        }
        if let Some(timeout) = timeout {
            command.env(TIMEOUT, timeout.as_secs().to_string());
        }
        let mut child = command.spawn().unwrap();
        Self {
            steps: child.stdin.take().unwrap(),
            lines: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
        }
    }

    pub fn check(&mut self) -> Option<String> {
        loop {
            let line = self.lines.next().unwrap().unwrap();
            if let Some((_, outcome)) = line.split_once(ENDED) {
                assert!(self.child.wait().unwrap().success());
                return Some(outcome.trim().to_owned());
            }
            if line.contains(SLEEPS) {
                return None;
            }
        }
    }

    pub fn pass(&mut self, awake: Duration, asleep: Duration) {
        writeln!(self.steps, "{} {}", awake.as_secs(), asleep.as_secs()).unwrap();
    }

    pub fn next(&mut self) -> Option<String> {
        self.pass(INTERVAL, Duration::ZERO);
        self.check()
    }

    pub fn ended(mut self) -> String {
        self.check().expect("the wait goes on")
    }

    pub fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

struct SteppedClock(Mutex<Moment>);

impl Clock for SteppedClock {
    fn now(&self) -> Moment {
        *self.0.lock().unwrap()
    }

    fn sleep(&self, _: Duration) {
        println!("{SLEEPS}");
        let mut step = String::new();
        io::stdin().read_line(&mut step).unwrap();
        let (awake, asleep) = step.trim().split_once(' ').unwrap();
        let [awake, asleep] =
            [awake, asleep].map(|seconds| Duration::from_secs(seconds.parse().unwrap()));
        let mut now = self.0.lock().unwrap();
        now.awake += awake;
        now.time += SignedDuration::try_from(awake + asleep).unwrap();
    }
}

fn summary(news: &News) -> String {
    let run = news.run.number;
    let what = match &news.what {
        What::Recorded(kind) => kind.to_string(),
        What::CiPassed { .. } => "ci_passed".to_owned(),
        What::ReportRefused(_) => "report_refused".to_owned(),
        What::PromptOpened(Wants::Permission { .. }) => "permission_needed".to_owned(),
        What::PromptOpened(Wants::Answer(_)) => "question_asked".to_owned(),
        What::PromptClosed(_) => "prompt_closed".to_owned(),
        What::Conflict(_) => "pr_conflict".to_owned(),
    };
    format!("{run} {what}")
}

#[test]
#[ignore = "run by the other tests, as a process whose clock they move"]
fn wait_as_a_child_process() {
    let studio = env::var_os(STUDIO).unwrap();
    let studio = Studio::open(Path::new(&studio), env::home_dir()).unwrap();
    let time: Timestamp = STARTED_AT.parse().unwrap();
    let clock = SteppedClock(Mutex::new(Moment {
        time,
        awake: Duration::ZERO,
    }));
    let timeout = env::var(TIMEOUT).ok();
    let timeout = timeout.map(|seconds| Duration::from_secs(seconds.parse().unwrap()));
    let waited = match studio.wait(&ALICE.parse().unwrap(), timeout, &clock) {
        Ok(waited) => waited,
        Err(error) => return println!("{ENDED} error: {error}"),
    };
    let outcome = match &waited.end {
        End::Events(news) => news.iter().map(summary).collect::<Vec<_>>().join(", "),
        End::TimedOut => "timed out".to_owned(),
        End::NothingInFlight => "nothing in flight".to_owned(),
    };
    if env::var_os(RETURNED).is_some() {
        waited.mark_returned().unwrap();
    }
    println!("{ENDED} {outcome}");
}
