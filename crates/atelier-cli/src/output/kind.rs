use std::io::{self, Write};

use atelier_core::domain::kind::{Deliverable, Kind, Kinds, Name};
use serde::Serialize;

use crate::output::json;

const DELIVERS_NOTHING: &str = "nothing";

#[derive(Serialize)]
struct KindJson<'a> {
    name: &'a Name,
    description: &'a str,
    delivers: Option<Deliverable>,
}

#[derive(Serialize)]
struct ShownJson<'a> {
    #[serde(flatten)]
    kind: KindJson<'a>,
    ready: Option<&'a str>,
    work: Option<&'a str>,
}

#[derive(Serialize)]
struct ListingJson<'a> {
    kinds: Vec<KindJson<'a>>,
}

impl<'a> From<&'a Kind> for KindJson<'a> {
    fn from(kind: &'a Kind) -> Self {
        Self {
            name: &kind.name,
            description: &kind.description,
            delivers: kind.delivers(),
        }
    }
}

pub(crate) fn listing_json(kinds: &Kinds) -> io::Result<()> {
    json(&ListingJson {
        kinds: kinds.iter().map(KindJson::from).collect(),
    })
}

pub(crate) fn listing_text(kinds: &Kinds) -> io::Result<()> {
    let mut out = io::stdout().lock();
    let names = kinds.iter().map(|kind| kind.name.as_str().len());
    let name_width = names.max().unwrap_or_default();
    for kind in kinds.iter() {
        writeln!(
            out,
            "{:name_width$}  {:12}  {}",
            kind.name,
            delivered(kind),
            kind.description
        )?;
    }
    Ok(())
}

pub(crate) fn shown_json(kind: &Kind) -> io::Result<()> {
    json(&ShownJson {
        kind: kind.into(),
        ready: kind.ready.as_deref(),
        work: kind.work_text(),
    })
}

pub(crate) fn shown_text(kind: &Kind) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{}  {}", kind.name, kind.description)?;
    writeln!(out, "delivers: {}", delivered(kind))?;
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

fn delivered(kind: &Kind) -> String {
    kind.delivers().map_or_else(
        || DELIVERS_NOTHING.to_owned(),
        |delivers| delivers.to_string(),
    )
}
