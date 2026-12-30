use atelier_core::domain::agent;
use atelier_core::paseo::updating::rename;
use atelier_core::studio::error::StudioError;
use clap::{Args, Subcommand};

use crate::commands::calling_thread;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct ThreadArgs {
    #[arg(long, global = true, help = "Print JSON")]
    json: bool,
    #[command(subcommand)]
    command: ThreadCommand,
}

#[derive(Subcommand)]
enum ThreadCommand {
    #[command(
        about = "Name the calling thread",
        long_about = "Set the title that Paseo shows for the calling thread, the Paseo agent that runs this command. Name it after the work it does. Leave a name alone that the user chose: this replaces it without asking, because Paseo doesn't say where a title came from."
    )]
    Name {
        #[arg(help = format!("One line of 1 to {} characters", agent::Name::LONGEST))]
        name: agent::Name,
    },
}

impl ThreadArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        match self.command {
            ThreadCommand::Name { name } => {
                let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
                rename(&thread, &name).map_err(StudioError::from)?;
                match self.json {
                    true => output::named_thread_json(&thread, &name)?,
                    false => output::line(&format!("named thread {thread} \"{name}\""))?,
                }
                Ok(())
            }
        }
    }
}
