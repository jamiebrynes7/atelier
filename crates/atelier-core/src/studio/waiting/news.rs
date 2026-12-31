use jiff::Timestamp;

use crate::domain::history::{CiResult, Kind};
use crate::domain::questions::Questions;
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
}

#[derive(Debug)]
pub enum What {
    Recorded(Kind),
    CiPassed {
        result: CiResult,
        readiness: Readiness,
    },
    ReportRefused(Problems),
    PermissionNeeded {
        tool: String,
    },
    QuestionAsked(Option<Questions>),
    Conflict(PullRequest),
}
