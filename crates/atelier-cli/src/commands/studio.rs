use std::env;
use std::path::{Path, PathBuf};

use atelier_core::domain::instructions;
use atelier_core::storage::init::Initialised;
use atelier_core::studio::Studio;
use clap::Subcommand;

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Subcommand)]
pub(crate) enum StudioCommand {
    #[command(about = "Create a studio, in a new or an existing git repository")]
    Init {
        #[arg(default_value = ".", help = "Where to create it")]
        directory: PathBuf,
    },
    #[command(
        about = "Show the studio's settings, for workers and for capturing ideas",
        long_about = "Show the settings in the studio's atelier.toml. Workers are started with those in the table [worker], which a repository can override: `atelier repository show <name>` prints the result. The agent that writes up an idea captured in Paseo is started with the `provider` and `model` in the table [capture]. What is missing there is filled in from [worker], except the model if the provider is another one."
    )]
    Show {
        #[command(flatten)]
        context: Context,
    },
    #[command(
        about = "Print the text that tells workers how to work or how to ask the user",
        long_about = "Print the text that tells workers how to work or how to ask the user, as the template it is, and on stderr where it comes from. A studio replaces the built-in text with its own file, instructions/<name>.md."
    )]
    Instructions {
        #[command(flatten)]
        context: Context,
        #[arg(value_name = "change|continue|probe|asking-the-user")]
        name: instructions::Name,
    },
}

impl StudioCommand {
    pub(crate) fn run(self) -> Result<(), Failure> {
        match self {
            Self::Init { directory } => init(&directory),
            Self::Show { context } => {
                let settings = context.open_studio()?.settings()?;
                match context.json {
                    true => output::studio::settings_json(&settings)?,
                    false => output::studio::settings_text(&settings)?,
                }
                Ok(())
            }
            Self::Instructions { context, name } => {
                let text = context.open_studio()?.instructions(name)?;
                match context.json {
                    true => output::instructions_json(&text)?,
                    false => output::instructions_text(&text)?,
                }
                Ok(())
            }
        }
    }
}

fn init(directory: &Path) -> Result<(), Failure> {
    let (studio, initialised) = Studio::init(directory, env::home_dir())?;
    let root = studio.root().display();
    output::line(&match initialised {
        Initialised::Created => format!("created a studio in {root}"),
        Initialised::AlreadyAStudio => format!("{root} is already a studio; nothing changed"),
    })?;
    Ok(())
}
