use std::env;
use std::path::PathBuf;

use atelier_core::storage::init::Initialised;
use atelier_core::studio::Studio;
use clap::Subcommand;

use crate::failure::Failure;
use crate::output;

#[derive(Subcommand)]
pub(crate) enum StudioCommand {
    #[command(about = "Create a studio, in a new or an existing git repository")]
    Init {
        #[arg(default_value = ".", help = "Where to create it")]
        directory: PathBuf,
    },
}

impl StudioCommand {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let Self::Init { directory } = self;
        let (studio, initialised) = Studio::init(&directory, env::home_dir())?;
        let root = studio.root().display();
        output::line(&match initialised {
            Initialised::Created => format!("created a studio in {root}"),
            Initialised::AlreadyAStudio => format!("{root} is already a studio; nothing changed"),
        })?;
        Ok(())
    }
}
