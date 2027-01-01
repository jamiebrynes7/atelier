use atelier_core::domain::kind;
use atelier_core::studio::error::StudioError;
use clap::{Args, Subcommand};

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct KindArgs {
    #[command(flatten)]
    context: Context,
    #[command(subcommand)]
    command: KindCommand,
}

#[derive(Subcommand)]
enum KindCommand {
    #[command(about = "List the kinds, and what a ticket of each delivers")]
    List,
    #[command(
        about = "Show what a kind needs before a ticket is ready, and how its workers go about it",
        long_about = "Show a kind with its texts. The ready text is for the thread, and says what a ticket needs before it is ready. The work text becomes part of the brief of every worker, and is shown as the template it is. A kind without a work text has all it needs in the other instructions."
    )]
    Show { name: kind::Name },
}

impl KindArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let kinds = self.context.open_studio()?.kinds();
        match (self.command, self.context.json) {
            (KindCommand::List, true) => output::kind::listing_json(&kinds)?,
            (KindCommand::List, false) => output::kind::listing_text(&kinds)?,
            (KindCommand::Show { name }, json) => {
                let kind = kinds.get(&name).map_err(StudioError::from)?;
                match json {
                    true => output::kind::shown_json(kind)?,
                    false => output::kind::shown_text(kind)?,
                }
            }
        }
        Ok(())
    }
}
