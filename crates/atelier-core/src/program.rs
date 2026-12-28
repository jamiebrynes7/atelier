use std::io::{self, Read};
use std::panic;
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(crate) enum Error {
    Run(io::Error),
    TimedOut(Duration),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Run(error)
    }
}

pub(crate) fn run(command: &mut Command, patience: Duration) -> Result<Output, Error> {
    let started = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let output = output_within(patience, started, &mut child);
    if output.is_err() {
        child.kill().ok();
        child.wait().ok();
    }
    output
}

fn output_within(patience: Duration, started: Instant, child: &mut Child) -> Result<Output, Error> {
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
    Ok(Output {
        status,
        stdout: received(stdout)?,
        stderr: received(stderr)?,
    })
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
