use std::thread;
use std::time::{Duration, Instant};

use jiff::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub time: Timestamp,
    pub awake: Duration,
}

pub trait Clock {
    fn now(&self) -> Moment;
    fn sleep(&self, duration: Duration);
}

#[derive(Debug)]
pub struct SystemClock {
    started: Instant,
}

impl SystemClock {
    pub fn start() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Moment {
        Moment {
            time: Timestamp::now(),
            awake: self.started.elapsed(),
        }
    }

    fn sleep(&self, duration: Duration) {
        thread::sleep(duration);
    }
}
