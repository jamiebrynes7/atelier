use jiff::Timestamp;

use crate::domain::history::{CiResult, Kind};
use crate::domain::prompt::Wants;
use crate::domain::report::Problems;
use crate::domain::repository::PullRequest;
use crate::domain::run;
use crate::github::pull_request::Readiness;
use crate::storage::waits::Mark;

#[derive(Debug)]
pub struct News {
    pub run: run::Id,
    pub time: Timestamp,
    pub what: What,
    pub(super) mark: Mark,
    pub(super) covers: Vec<Mark>,
}

impl News {
    pub(super) fn new(run: &run::Id, time: Timestamp, what: What, mark: Mark) -> Self {
        Self {
            run: run.clone(),
            time,
            what,
            mark,
            covers: Vec::new(),
        }
    }

    pub(super) fn is_closing(&self) -> bool {
        matches!(
            self.what,
            What::PromptClosed(_) | What::Recorded(Kind::RequestClosed(_))
        )
    }

    pub(super) fn is_trouble(&self) -> bool {
        matches!(&self.what, What::Recorded(kind) if kind.is_trouble())
    }
}

#[derive(Debug)]
pub enum What {
    Recorded(Kind),
    CiPassed {
        result: CiResult,
        readiness: Readiness,
    },
    ReportRefused(Problems),
    PromptOpened(Wants),
    PromptClosed(Wants),
    Conflict(PullRequest),
}
