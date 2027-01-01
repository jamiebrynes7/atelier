pub(crate) mod commit;
pub(crate) mod kind;
pub(crate) mod overview;
pub(crate) mod reconcile;
pub(crate) mod repository;
pub(crate) mod run;
pub(crate) mod studio;
pub(crate) mod thread;
pub(crate) mod ticket;
pub(crate) mod wait;
pub(crate) mod workstream;

use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use atelier_core::domain::agent;
use atelier_core::studio::Studio;
use clap::Args;

use crate::failure::Failure;

pub(crate) const AGENT_ID: &str = "PASEO_AGENT_ID";

#[derive(Args)]
pub(crate) struct Context {
    #[arg(
        long,
        global = true,
        env = "ATELIER_STUDIO",
        value_name = "DIRECTORY",
        help = "The studio to use, instead of the one around the current directory"
    )]
    studio: Option<PathBuf>,
    #[arg(long, global = true, help = "Print JSON")]
    json: bool,
}

impl Context {
    fn open_studio(&self) -> Result<Studio, Failure> {
        Ok(match &self.studio {
            Some(root) => Studio::open(root, env::home_dir())?,
            None => {
                let directory = env::current_dir().map_err(Failure::CurrentDirectory)?;
                Studio::containing(&directory, env::home_dir())?
            }
        })
    }
}

fn calling_thread() -> Result<Option<agent::Id>, Failure> {
    match env::var_os(AGENT_ID) {
        Some(id) if !id.is_empty() => Ok(Some(id.to_string_lossy().parse()?)),
        Some(_) | None => Ok(None),
    }
}

fn body_text(argument: String) -> Result<String, Failure> {
    let mut body = argument;
    if body == "-" {
        body = stdin_text().map_err(Failure::Body)?;
    }
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    Ok(body)
}

fn file_text(file: &str) -> io::Result<String> {
    match file {
        "-" => stdin_text(),
        file => fs::read_to_string(file),
    }
}

fn stdin_text() -> io::Result<String> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    Ok(text)
}
