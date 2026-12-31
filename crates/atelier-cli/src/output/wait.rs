use std::io::{self, Write};

use atelier_core::domain::history::{Event, Kind, Requested};
use atelier_core::domain::prompt::Wants;
use atelier_core::domain::questions::Questions;
use atelier_core::domain::repository::PullRequest;
use atelier_core::domain::{run, ticket};
use atelier_core::studio::waiting::news::{News, What};
use atelier_core::studio::waiting::{End, Waited};
use jiff::Timestamp;
use serde::Serialize;

use crate::output::history::described;

const ANSWERED_IN_CHAT: &str = "  the user answers in the worker's chat";
const ANSWER_IS_IN_CHAT: &str = "  the answer is in the worker's chat";
const END_IS_IN_CHAT: &str = "  how it ended is in the worker's chat";

#[derive(Serialize)]
struct WaitedJson<'a> {
    ended: &'static str,
    events: Vec<NewsJson<'a>>,
}

#[derive(Serialize)]
struct NewsJson<'a> {
    ticket: &'a ticket::Id,
    #[serde(flatten)]
    details: DetailsJson<'a>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum DetailsJson<'a> {
    Recorded {
        #[serde(flatten)]
        event: Event,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Unrecorded {
        time: Timestamp,
        run: &'a run::Id,
        #[serde(flatten)]
        kind: UnrecordedJson<'a>,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum UnrecordedJson<'a> {
    ReportRefused {
        problems: Vec<String>,
    },
    PermissionNeeded {
        tool: &'a str,
    },
    QuestionAsked(QuestionJson<'a>),
    PromptClosed {
        #[serde(flatten)]
        prompt: PromptJson<'a>,
    },
    PrConflict {
        pr: &'a PullRequest,
    },
}

#[derive(Serialize)]
#[serde(tag = "prompt", rename_all = "snake_case")]
enum PromptJson<'a> {
    Permission { tool: &'a str },
    Question(QuestionJson<'a>),
}

impl<'a> From<&'a Wants> for PromptJson<'a> {
    fn from(wants: &'a Wants) -> Self {
        match wants {
            Wants::Permission { tool } => Self::Permission { tool },
            Wants::Answer(asked) => Self::Question(asked.as_ref().into()),
        }
    }
}

#[derive(Serialize)]
struct QuestionJson<'a> {
    question: Option<&'a str>,
    more: Option<usize>,
}

impl<'a> From<Option<&'a Questions>> for QuestionJson<'a> {
    fn from(asked: Option<&'a Questions>) -> Self {
        Self {
            question: asked.map(|asked| asked.first.as_str()),
            more: asked.map(|asked| asked.more),
        }
    }
}

impl<'a> From<&'a News> for NewsJson<'a> {
    fn from(news: &'a News) -> Self {
        let News {
            run, time, what, ..
        } = news;
        let unrecorded = |kind| DetailsJson::Unrecorded {
            time: *time,
            run,
            kind,
        };
        let recorded = |kind, reason| DetailsJson::Recorded {
            event: Event { time: *time, kind },
            reason,
        };
        Self {
            ticket: &run.ticket,
            details: match what {
                What::Recorded(kind) => recorded(kind.clone(), None),
                What::CiPassed { result, readiness } => {
                    let kind = Kind::CiPassed(result.clone());
                    recorded(kind, readiness.obstacle().map(ToString::to_string))
                }
                What::ReportRefused(problems) => unrecorded(UnrecordedJson::ReportRefused {
                    problems: problems.list().iter().map(ToString::to_string).collect(),
                }),
                What::PromptOpened(Wants::Permission { tool }) => {
                    unrecorded(UnrecordedJson::PermissionNeeded { tool })
                }
                What::PromptOpened(Wants::Answer(asked)) => {
                    unrecorded(UnrecordedJson::QuestionAsked(asked.as_ref().into()))
                }
                What::PromptClosed(wants) => unrecorded(UnrecordedJson::PromptClosed {
                    prompt: wants.into(),
                }),
                What::Conflict(pr) => unrecorded(UnrecordedJson::PrConflict { pr }),
            },
        }
    }
}

pub(crate) fn json(waited: &Waited) -> io::Result<()> {
    super::json(&WaitedJson {
        ended: match waited.end {
            End::Events(_) => "events",
            End::TimedOut => "timed_out",
            End::NothingInFlight => "nothing_in_flight",
        },
        events: waited.news().iter().map(NewsJson::from).collect(),
    })
}

pub(crate) fn text(waited: &Waited) -> io::Result<()> {
    let mut out = io::stdout().lock();
    match &waited.end {
        End::NothingInFlight => {
            writeln!(out, "nothing is in flight: this thread has no active run")
        }
        End::TimedOut => writeln!(out, "timed out: nothing happened; wait again"),
        End::Events(news) => news.iter().try_for_each(|news| news_text(&mut out, news)),
    }
}

fn news_text(out: &mut impl Write, news: &News) -> io::Result<()> {
    let News {
        run, time, what, ..
    } = news;
    write!(out, "{time}  {}: ", run.ticket)?;
    match what {
        What::Recorded(kind) => {
            writeln!(out, "{}", described(kind))?;
            match kind {
                Kind::Reported(_) | Kind::Answered(_) => {
                    writeln!(
                        out,
                        "  the report is saved; read it: atelier run show {run}"
                    )
                }
                Kind::RequestOpened(Requested { link: None, .. }) => {
                    writeln!(out, "{ANSWERED_IN_CHAT}")
                }
                Kind::RequestClosed(_) => writeln!(out, "{ANSWER_IS_IN_CHAT}"),
                _ => Ok(()),
            }
        }
        What::CiPassed { result, readiness } => {
            let commit = &result.commit;
            writeln!(out, "{}", described(&Kind::CiPassed(result.clone())))?;
            match readiness.obstacle() {
                Some(obstacle) => writeln!(out, "  not ready to merge: {obstacle}"),
                None => writeln!(out, "  {commit} can be merged"),
            }
        }
        What::ReportRefused(problems) => {
            writeln!(
                out,
                "the report of run {run} was not saved, because of:{problems}"
            )
        }
        What::PromptOpened(Wants::Permission { tool }) => {
            writeln!(
                out,
                "run {run}: its worker waits for permission to use {tool}"
            )
        }
        What::PromptOpened(Wants::Answer(asked)) => {
            let asked = questions(asked.as_ref());
            writeln!(out, "run {run}: its worker asks the user {asked}")?;
            writeln!(out, "{ANSWERED_IN_CHAT}")
        }
        What::PromptClosed(wants) => {
            write!(out, "run {run}: its worker no longer ")?;
            match wants {
                Wants::Permission { tool } => {
                    writeln!(out, "waits for permission to use {tool}")?;
                }
                Wants::Answer(asked) => {
                    writeln!(out, "asks the user {}", questions(asked.as_ref()))?;
                }
            }
            writeln!(out, "{END_IS_IN_CHAT}")
        }
        What::Conflict(pr) => writeln!(out, "run {run}: {pr} conflicts with its base branch"),
    }
}

fn questions(asked: Option<&Questions>) -> String {
    match asked {
        None => "a question".to_owned(),
        Some(Questions { first, more: 0 }) => format!("`{first}`"),
        Some(Questions { first, more: 1 }) => format!("`{first}` and 1 more question"),
        Some(Questions { first, more }) => format!("`{first}` and {more} more questions"),
    }
}
