use std::io::{self, Write};
use std::path::PathBuf;

use atelier_core::domain::kind::look::{Color, Icon};
use atelier_core::domain::kind::{Deliverable, Kind, Name};
use atelier_core::storage::kind::{Kinds, Origin, Stored};
use serde::Serialize;

use crate::output::{UnreadableJson, json};

const DELIVERS_NOTHING: &str = "nothing";

#[derive(Serialize)]
struct KindJson<'a> {
    name: &'a Name,
    description: &'a str,
    delivers: Option<Deliverable>,
    origin: &'static str,
    icon: &'a Icon,
    color: Color,
}

#[derive(Serialize)]
struct ShownJson<'a> {
    #[serde(flatten)]
    kind: KindJson<'a>,
    files: Vec<PathBuf>,
    ready: Option<&'a str>,
    work: Option<&'a str>,
}

#[derive(Serialize)]
struct ListingJson<'a> {
    kinds: Vec<KindJson<'a>>,
    unreadable: Vec<UnreadableJson<'a>>,
}

impl<'a> From<&'a Stored> for KindJson<'a> {
    fn from(stored: &'a Stored) -> Self {
        let kind = &stored.kind;
        Self {
            name: &kind.name,
            description: &kind.description,
            delivers: kind.delivers(),
            origin: named(stored.origin()),
            icon: &kind.look.icon,
            color: kind.look.color,
        }
    }
}

pub(crate) fn looks_replaced<'a>(kinds: impl IntoIterator<Item = &'a Stored>) {
    for problem in kinds
        .into_iter()
        .filter_map(|own| own.problem_of_look.as_ref())
    {
        eprintln!("atelier: the default is shown instead: {problem}");
    }
}

pub(crate) fn listing_json(kinds: &Kinds) -> io::Result<()> {
    json(&ListingJson {
        kinds: kinds.usable.iter().map(KindJson::from).collect(),
        unreadable: UnreadableJson::list(&kinds.broken),
    })
}

pub(crate) fn listing_text(kinds: &Kinds) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let names = kinds.usable.iter().map(|own| own.kind.name.as_str().len());
    let name_width = names.max().unwrap_or_default();
    let icons = kinds
        .usable
        .iter()
        .map(|own| own.kind.look.icon.to_string().len());
    let icon_width = icons.max().unwrap_or_default();
    for stored in &kinds.usable {
        let kind = &stored.kind;
        writeln!(
            out,
            "{:name_width$}  {:12}  {:10}  {:icon_width$}  {:6}  {}",
            kind.name,
            delivered(kind),
            named(stored.origin()),
            kind.look.icon,
            kind.look.color,
            kind.description
        )?;
    }
    Ok(())
}

pub(crate) fn shown_json(stored: &Stored) -> io::Result<()> {
    json(&ShownJson {
        kind: stored.into(),
        files: stored.own_files().collect(),
        ready: stored.kind.ready.as_deref(),
        work: stored.kind.work_text(),
    })
}

pub(crate) fn shown_text(stored: &Stored) -> io::Result<()> {
    let kind = &stored.kind;
    let mut out = io::stdout().lock();
    writeln!(out, "{}  {}", kind.name, kind.description)?;
    writeln!(out, "delivers: {}", delivered(kind))?;
    writeln!(out, "origin:   {}", named(stored.origin()))?;
    writeln!(out, "icon:     {}, {}", kind.look.icon, kind.look.color)?;
    for file in stored.own_files() {
        writeln!(out, "file:     {}", file.display())?;
    }
    for (heading, text) in [
        ("before a ticket is ready", kind.ready.as_deref()),
        ("how a worker goes about it", kind.work_text()),
    ] {
        if let Some(text) = text {
            writeln!(out, "\n{heading}:\n\n{}", text.trim_end())?;
        }
    }
    Ok(())
}

fn named(origin: Origin) -> &'static str {
    match origin {
        Origin::BuiltIn => "built-in",
        Origin::Overridden => "overridden",
        Origin::Studio => "studio",
    }
}

fn delivered(kind: &Kind) -> String {
    kind.delivers().map_or_else(
        || DELIVERS_NOTHING.to_owned(),
        |delivers| delivers.to_string(),
    )
}
