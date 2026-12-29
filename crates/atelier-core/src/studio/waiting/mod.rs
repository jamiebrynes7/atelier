pub mod news;
mod outages;
mod watch;

use std::time::Duration;

use jiff::SignedDuration;

use crate::clock::Clock;
use crate::domain::{agent, run};
use crate::storage::error::Unreadable;
use crate::studio::Studio;
use crate::studio::cleanup::Kept;
use crate::studio::error::StudioError;
use crate::studio::outside::Failure;
use crate::studio::outside::pull_request::CI_SETTLED;
use crate::studio::waiting::news::News;
use crate::studio::waiting::watch::Watch;

pub const INTERVAL: Duration = CI_SETTLED.unsigned_abs();

#[derive(Debug)]
pub struct Waited<'a> {
    pub end: End,
    pub kept: Vec<Kept>,
    pub ignored: Vec<IgnoredFields>,
    pub unreadable: Vec<Unreadable>,
    pub unreachable: Vec<Failure>,
    watch: Watch<'a>,
}

#[derive(Debug)]
pub enum End {
    Events(Vec<News>),
    TimedOut,
    NothingInFlight,
}

#[derive(Debug)]
pub struct IgnoredFields {
    pub run: run::Id,
    pub fields: Vec<String>,
}

impl Waited<'_> {
    pub fn news(&self) -> &[News] {
        match &self.end {
            End::Events(news) => news,
            End::TimedOut | End::NothingInFlight => &[],
        }
    }

    pub fn mark_returned(mut self) -> Result<(), StudioError> {
        match self.end {
            End::Events(news) => self.watch.mark_returned(news),
            End::TimedOut | End::NothingInFlight => Ok(()),
        }
    }
}

impl Studio {
    pub fn wait(
        &self,
        thread: &agent::Id,
        timeout: Option<Duration>,
        clock: &impl Clock,
    ) -> Result<Waited<'_>, StudioError> {
        let started = clock.now();
        let mut watch = Watch::begin(self, thread, started)?;
        let (end, unreachable) = loop {
            let checked = watch.check(clock.now())?;
            if !checked.news.is_empty() {
                break (End::Events(checked.news), checked.failures);
            }
            if !checked.is_anything_in_flight {
                break (End::NothingInFlight, checked.failures);
            }
            let left = timeout.map(|timeout| {
                let waited = clock.now().time.duration_since(started.time);
                let waited = waited.max(SignedDuration::ZERO).unsigned_abs();
                timeout.saturating_sub(waited)
            });
            if left == Some(Duration::ZERO) {
                break (End::TimedOut, checked.failures);
            }
            clock.sleep(left.map_or(INTERVAL, |left| left.min(INTERVAL)));
        };
        Ok(Waited {
            end,
            kept: std::mem::take(&mut watch.kept),
            ignored: std::mem::take(&mut watch.ignored),
            unreadable: std::mem::take(&mut watch.unreadable),
            unreachable,
            watch,
        })
    }
}
