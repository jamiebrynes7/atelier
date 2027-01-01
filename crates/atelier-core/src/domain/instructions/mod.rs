mod tags;

use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use minijinja::{Environment, ErrorKind, UndefinedBehavior, Value, context};
use thiserror::Error;

use crate::domain::kind::{self, Deliverable};
use crate::domain::passage::Passage;
use crate::domain::repository::Branch;
use crate::domain::run::{self, Run};
use crate::domain::text::InvalidLine;
use crate::domain::ticket::ReviewLevel;
use crate::domain::title::Title;

const REVIEW_LEVEL: &str = "review_level";
const VARIABLES: [&str; 8] = [
    "run",
    "ticket",
    "title",
    "repository",
    "branch",
    "base_branch",
    "base_commit",
    REVIEW_LEVEL,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    Change,
    Continue,
    Probe,
    AskingTheUser,
}

impl Name {
    pub(crate) fn of_work(kind: run::Kind) -> Self {
        match kind {
            run::Kind::Change => Self::Change,
            run::Kind::Probe => Self::Probe,
        }
    }

    pub(crate) fn built_in(self) -> &'static str {
        match self {
            Self::Change => include_str!("change.md"),
            Self::Continue => include_str!("continue.md"),
            Self::Probe => include_str!("probe.md"),
            Self::AskingTheUser => include_str!("asking-the-user.md"),
        }
    }

    pub(crate) fn scope(self) -> Scope {
        match self {
            Self::Change | Self::Continue => Scope::Reviewed,
            Self::Probe | Self::AskingTheUser => Scope::Any,
        }
    }
}

impl FromStr for Name {
    type Err = InvalidName;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "change" => Ok(Self::Change),
            "continue" => Ok(Self::Continue),
            "probe" => Ok(Self::Probe),
            "asking-the-user" => Ok(Self::AskingTheUser),
            _ => Err(InvalidName),
        }
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Self::Change => "change",
            Self::Continue => "continue",
            Self::Probe => "probe",
            Self::AskingTheUser => "asking-the-user",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the instructions are `change`, `continue`, `probe` and `asking-the-user`")]
pub struct InvalidName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Reviewed,
    Any,
}

impl Scope {
    fn variables(self) -> impl Iterator<Item = &'static str> {
        VARIABLES
            .into_iter()
            .filter(move |&variable| variable != REVIEW_LEVEL || self == Self::Reviewed)
    }
}

impl From<Deliverable> for Scope {
    fn from(deliverable: Deliverable) -> Self {
        match deliverable {
            Deliverable::PullRequest => Self::Reviewed,
            Deliverable::Answer => Self::Any,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Values<'a> {
    pub(crate) id: &'a run::Id,
    pub(crate) run: &'a Run,
    pub(crate) title: &'a Title,
    pub(crate) base_branch: &'a Branch,
    pub(crate) review_level: ReviewLevel,
}

#[derive(Debug)]
pub(crate) struct Instructions {
    pub(crate) kind: Option<KindOfWork>,
    pub(crate) work: Passage,
    pub(crate) asking: Passage,
}

#[derive(Debug)]
pub(crate) struct KindOfWork {
    pub(crate) name: kind::Name,
    pub(crate) text: Passage,
}

impl From<&Values<'_>> for Value {
    fn from(values: &Values<'_>) -> Self {
        let Values { id, run, .. } = values;
        context! {
            run => id.to_string(),
            ticket => id.ticket.to_string(),
            title => values.title.as_ref(),
            repository => run.repository.as_str(),
            branch => run.branch.as_str(),
            base_branch => values.base_branch.as_str(),
            base_commit => run.base_commit.as_str(),
            review_level => values.review_level.to_string(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Template {
    scope: Scope,
    source: String,
}

impl Template {
    pub(crate) fn parse(scope: Scope, source: String) -> Result<Self, Invalid> {
        if source.trim().is_empty() {
            return Err(Invalid::Blank);
        }
        let template = Self { scope, source };
        template.check_variables()?;
        template.check_with_samples()?;
        Ok(template)
    }

    pub(crate) fn fill(&self, values: &Values<'_>) -> Result<Passage, Invalid> {
        let text = self
            .render(values.into())
            .map_err(|error| self.invalid(&error))?;
        text.parse().map_err(|_| Invalid::BlankForThisRun)
    }

    fn check_variables(&self) -> Result<(), Invalid> {
        let environment = Environment::empty();
        let parsed = environment
            .template_from_str(&self.source)
            .map_err(|error| self.invalid(&error))?;
        let unknown = parsed
            .undeclared_variables(false)
            .into_iter()
            .filter(|used| self.scope.variables().all(|known| known != used))
            .map(|used| (first_use(&self.source, &used), used))
            .min();
        let Some((place, variable)) = unknown else {
            return Ok(());
        };
        let known: Vec<_> = self.scope.variables().collect();
        Err(Invalid::Line(InvalidLine::at(
            &self.source,
            place,
            format!(
                "unknown variable `{variable}`; the variables are {}",
                known.join(", ")
            ),
        )))
    }

    fn check_with_samples(&self) -> Result<(), Invalid> {
        for level in [ReviewLevel::Full, ReviewLevel::Light] {
            if let Err(error) = self.render(sample(level))
                && matches!(
                    error.kind(),
                    ErrorKind::UnknownFilter | ErrorKind::UnknownTest | ErrorKind::UnknownMethod
                )
            {
                return Err(self.invalid(&error));
            }
        }
        Ok(())
    }

    fn render(&self, values: Value) -> Result<String, minijinja::Error> {
        let mut environment = Environment::empty();
        environment.set_undefined_behavior(UndefinedBehavior::Strict);
        environment.render_str(&tags::without_lines_of_tags(&self.source), values)
    }

    fn invalid(&self, error: &minijinja::Error) -> Invalid {
        let kind = error.kind();
        let message = match error.detail() {
            Some(detail) => format!("{kind}: {detail}"),
            None => kind.to_string(),
        };
        let number = error.line().unwrap_or(1);
        Invalid::Line(InvalidLine::new(&self.source, number, message))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Invalid {
    #[error("the file is empty; write the instructions, or remove it to use the built-in ones")]
    Blank,
    #[error("its text comes out empty for this run")]
    BlankForThisRun,
    #[error(transparent)]
    Line(InvalidLine),
}

fn sample(level: ReviewLevel) -> Value {
    let values = VARIABLES.into_iter().map(|variable| match variable {
        REVIEW_LEVEL => (variable, level.to_string()),
        _ => (variable, variable.to_owned()),
    });
    Value::from_pairs(values)
}

fn first_use(source: &str, variable: &str) -> usize {
    let places = words(source, variable);
    let is_unused_from = |&place: &usize| {
        let mut source = source.to_owned();
        for &later in places.iter().rev().take_while(|&&later| later >= place) {
            source.replace_range(later..later + variable.len(), VARIABLES[0]);
        }
        let environment = Environment::empty();
        environment
            .template_from_str(&source)
            .is_ok_and(|parsed| !parsed.undeclared_variables(false).contains(variable))
    };
    let first = places.iter().rev().copied().find(is_unused_from);
    first.or(places.first().copied()).unwrap_or_default()
}

fn words(text: &str, word: &str) -> Vec<usize> {
    text.match_indices(word)
        .map(|(start, _)| start)
        .filter(|&start| {
            !text[..start].ends_with(tags::is_in_word)
                && !text[start + word.len()..].starts_with(tags::is_in_word)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::host;

    const ALL: [Name; 4] = [
        Name::Change,
        Name::Continue,
        Name::Probe,
        Name::AskingTheUser,
    ];
    const COMMIT: &str = "1e36698bc421c0d3fcce19d287afb10c4cef5397";

    fn fill(name: Name, source: &str, review_level: ReviewLevel) -> Result<String, Invalid> {
        let run = Run {
            kind: run::Kind::Change,
            ticket_kind: None,
            repository: "site".parse().unwrap(),
            host: host::Name::Local,
            branch: "t-7k2m-02-show".parse().unwrap(),
            base_commit: COMMIT.parse().unwrap(),
            criteria: Vec::new(),
            criteria_chosen: false,
            dispatched_at: "2026-12-28T10:00:00Z".parse().unwrap(),
            continues: None,
            worker: None,
            accepted: None,
            end: None,
        };
        let values = Values {
            id: &"t-7k2m-02".parse().unwrap(),
            run: &run,
            title: &"Show {{ run }} & {% if %}".parse().unwrap(),
            base_branch: &"release/1".parse().unwrap(),
            review_level,
        };
        let template = Template::parse(name.scope(), source.to_owned())?;
        Ok(template.fill(&values)?.to_string())
    }

    fn change(source: &str) -> String {
        fill(Name::Change, source, ReviewLevel::Full).unwrap()
    }

    fn error(name: Name, source: &str) -> String {
        let error = Template::parse(name.scope(), source.to_owned()).unwrap_err();
        error.to_string()
    }

    #[test]
    fn every_variable_is_filled_in_and_never_read_as_template() {
        let expected = [
            ("run", "t-7k2m-02"),
            ("ticket", "t-7k2m"),
            ("title", "Show {{ run }} & {% if %}"),
            ("repository", "site"),
            ("branch", "t-7k2m-02-show"),
            ("base_branch", "release/1"),
            ("base_commit", COMMIT),
            (REVIEW_LEVEL, "full"),
        ];
        assert_eq!(expected.map(|(variable, _)| variable), VARIABLES);
        for (variable, value) in expected {
            assert_eq!(
                change(&format!("<{{{{ {variable} }}}}>")),
                format!("<{value}>")
            );
        }
    }

    #[test]
    fn the_review_level_is_known_only_where_a_change_is_reviewed() {
        let source = "a\n{% if review_level == \"light\" %}b{% else %}c{% endif %}";
        for (level, text) in [(ReviewLevel::Light, "a\nb"), (ReviewLevel::Full, "a\nc")] {
            for name in [Name::Change, Name::Continue] {
                assert_eq!(fill(name, source, level).unwrap(), text);
            }
        }
        for name in [Name::Probe, Name::AskingTheUser] {
            let error = error(name, source);
            assert!(
                error.starts_with("line 2, ") && error.contains("unknown variable `review_level`"),
                "{error}"
            );
        }
    }

    #[test]
    fn a_line_of_tags_leaves_no_line_and_other_lines_stay_apart() {
        for (source, text) in [
            ("a\n{% if run %}\nb\n{% endif %}\nc", "a\nb\nc"),
            (
                "a\r\n  {% if run %}  \r\n  b\r\n{% endif %}\r\nc",
                "a\r\n  b\r\nc",
            ),
            ("a\n{# why #}\n\nb", "a\n\nb"),
            ("a\n{% if run %}{% endif %} {# why #}\nb", "a\nb"),
            ("a{% if run %} b{% endif %}\nc", "a b\nc"),
            ("a\n  {% if run %}- b{% endif %}\nc", "a\n  - b\nc"),
            ("a\n\n{% if run -%}\n\nb\n{%- endif +%}\nc", "a\n\nbc"),
            (
                "{% raw %}\n{% if x %}\n{{ y }}\n{% endraw %}\nz",
                "{% if x %}\n{{ y }}\nz",
            ),
            ("{#}\nfoo\n#}\nb", "b"),
            ("a\n{# two\nlines #}\nb", "a\nb"),
            (
                "a\n{% if run\n  and branch %}\nb\n{% endif %}\nc",
                "a\nb\nc",
            ),
            ("{# {% raw %} #}\n{% if run %}\nb\n{% endif %}\nc", "b\nc"),
            ("{% raw %}{% if x %}{% endraw %}\nb", "{% if x %}\nb"),
            (
                "{{ '{% raw %}' }}\n{% if run == '%}' %}\n{% endif %}\nb",
                "{% raw %}\nb",
            ),
        ] {
            assert_eq!(change(source), text, "{source}");
        }
    }

    #[test]
    fn what_is_wrong_is_named_with_its_line() {
        for (source, line, reason) in [
            ("a\n{% if %}\nb{% endif %}", "line 2, `{% if %}`", "syntax"),
            ("a\n{% if run %}\nb", "line 2", "syntax"),
            ("a\n{{ run", "line 2", "syntax"),
            (
                "a\n{% include 'probe.md' %}",
                "line 2",
                "unknown statement include",
            ),
            (
                "a\n{% extends 'probe.md' %}",
                "line 2",
                "unknown statement extends",
            ),
            ("a\n\n{{ rum }}", "line 3, `{{ rum }}`", "variable `rum`"),
            (
                "rum\n{% if not run %}\n{{ rum }}\n{% endif %}",
                "line 3",
                "variable `rum`",
            ),
            (
                "{% for x in [1] %}\n{{ x }}\n{% endfor %}\n{{ x }}\n{{ x }}",
                "line 4",
                "variable `x`",
            ),
            ("{{ run.rum }}\n{{ b }}\n{{ a }}", "line 2", "variable `b`"),
            (
                "a\n{{ endif }}\n{% if run %}b{% endif %}",
                "line 2",
                "`endif`",
            ),
            ("a\n{{ run|shout }}", "line 2", "filter shout is unknown"),
            (
                "a\n{% if run is odd %}b{% endif %}",
                "line 2",
                "unknown test",
            ),
            ("{{ who }}\n{% set who = 1 %}", "line 1", "variable `who`"),
            (
                "{% for x in [1] %}{% set y = 1 %}{% endfor %}\n{{ y }}",
                "line 2",
                "variable `y`",
            ),
            (
                "{% if run %}{% set y = 1 %}\n{% else %}{{ y }}{% endif %}",
                "line 2",
                "variable `y`",
            ),
            ("a\n{{ title.upper() }}", "line 2", "unknown method"),
        ] {
            let error = error(Name::Change, source);
            assert!(error.starts_with(line) && error.contains(reason), "{error}");
            assert_eq!(error.lines().count(), 1, "{error}");
        }
    }

    #[test]
    fn a_variable_can_be_set_for_what_follows_in_its_block() {
        let source = "{% set who = 'you' if review_level == 'full' else 'me' %}{% if run %}{% set how = 'now' %}Ask {{ who }} {{ how }}{% endif %}";
        for (level, text) in [
            (ReviewLevel::Full, "Ask you now"),
            (ReviewLevel::Light, "Ask me now"),
        ] {
            assert_eq!(fill(Name::Change, source, level).unwrap(), text);
        }
        let source = "{% set who = 'you' %}{% if run %}{% set who = 'me' %}{% endif %}{{ who }}";
        assert_eq!(change(source), "me");
        let source =
            "{% set who = 'you' %}{% for x in [1] %}{% set who = x %}{% endfor %}{{ who }}";
        assert_eq!(change(source), "you");
    }

    #[test]
    fn a_text_is_judged_by_the_values_of_the_run() {
        let source = "a\n{{ {'site': 'make'}[repository] }}";
        assert_eq!(change(source), "a\nmake");
        let error = fill(
            Name::Change,
            &source.replace("site", "api"),
            ReviewLevel::Full,
        );
        let error = error.unwrap_err().to_string();
        assert!(
            error.starts_with("line 2, ") && error.contains("undefined"),
            "{error}"
        );
    }

    #[test]
    fn a_text_that_is_or_comes_out_empty_is_refused() {
        for source in ["", " \n\t\n"] {
            let parsed = Template::parse(Name::Probe.scope(), source.to_owned());
            assert_eq!(parsed.unwrap_err(), Invalid::Blank);
        }
        let source = "{% if review_level == \"light\" %}\na\n{% endif %}\n";
        let filled = |level| fill(Name::Change, source, level);
        assert_eq!(filled(ReviewLevel::Light).unwrap(), "a");
        assert_eq!(filled(ReviewLevel::Full), Err(Invalid::BlankForThisRun));
    }

    #[test]
    fn the_built_in_texts_are_filled_in_for_every_run() {
        for name in ALL {
            for level in [ReviewLevel::Full, ReviewLevel::Light] {
                let text = fill(name, name.built_in(), level).unwrap();
                assert!(!text.contains("{{") && !text.contains("{%"), "{text}");
                assert!(!text.contains("\n\n\n"), "{text}");
                assert_eq!(name.to_string().parse(), Ok(name));
                let is_about_asking = name == Name::AskingTheUser;
                assert_eq!(text.contains("in this chat"), is_about_asking, "{text}");
            }
        }
    }

    #[test]
    fn the_built_in_change_has_its_steps_in_order_at_either_level() {
        for (level, user_review) in [
            (ReviewLevel::Full, "4. Ask the user to review"),
            (ReviewLevel::Light, "4. The user has decided"),
        ] {
            let text = fill(Name::Change, Name::Change.built_in(), level).unwrap();
            let steps: Vec<_> = text.lines().take_while(|line| !line.is_empty()).collect();
            let expected = [
                "1. Settle",
                "2. Do the work. If this brief has a section \"This kind of work\", go about it",
                "3. Once the checks pass, have subagents review",
                user_review,
                "5. Push the branch and open a pull request against `release/1`",
                "6. End with the report",
            ];
            assert_eq!(steps.len(), expected.len(), "{text}");
            for (step, start) in steps.iter().zip(expected) {
                assert!(step.starts_with(start), "{step}");
            }
            for rule in [
                "One looks for bugs",
                "One looks at the design",
                &format!("`git diff {COMMIT}...<this round's commit>`"),
                "at most three",
            ] {
                assert!(text.contains(rule), "{rule} is not in: {text}");
            }
            assert!(!text.contains("skill"), "{text}");
        }
    }

    #[test]
    fn a_continued_run_asks_for_a_review_only_if_the_level_is_full() {
        for (level, user_review) in [
            (ReviewLevel::Full, "5. If the fix changes behaviour, ask"),
            (ReviewLevel::Light, "5. The user has decided"),
        ] {
            let text = fill(Name::Continue, Name::Continue.built_in(), level).unwrap();
            let steps: Vec<_> = text.lines().take_while(|line| !line.is_empty()).collect();
            let expected = [
                "1. Find the cause before you change anything",
                "2. Fix it with as small a change as possible",
                "3. Have subagents review",
                "4. If the fix changes what the user sees",
                user_review,
                "6. Amend the commit",
            ];
            assert_eq!(steps.len(), expected.len(), "{text}");
            for (step, start) in steps.iter().zip(expected) {
                assert!(step.starts_with(start), "{step}");
            }
            for rule in ["git push --force-with-lease", "rebase without conflicts"] {
                assert!(text.contains(rule), "{rule} is not in: {text}");
            }
        }
    }
}
