use atelier_core::domain::kind;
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
    #[command(
        about = "List the kinds, and what a ticket of each delivers",
        long_about = "List the kinds, what a ticket of each delivers, and whether the kind is built in, overridden or the studio's own. A folder kinds/<name>/ in the studio defines a kind. Its config.toml has a `description`, and as `delivers` either \"pull-request\" or \"answer\". It can also have an `icon`, named as on lucide.dev, and a `color`: gray, red, orange, yellow, green, teal, blue, purple or pink. Paseo shows them with the kind's tickets. Two files are optional: ready.md says what a ticket needs before it is ready, and work.md how a worker goes about it. A folder named like a built-in kind replaces only what its files hold, and can't change what the kind delivers. A kind that can't be used is named with its file and the problem."
    )]
    List,
    #[command(
        about = "Show what a kind needs before a ticket is ready, and how its workers go about it",
        long_about = "Show a kind with its texts. The ready text is for the thread, and says what a ticket needs before it is ready. The work text becomes part of the brief of every worker, and is shown as the template it is. A kind without a work text has all it needs in the other instructions. The files that come from the studio are named."
    )]
    Show { name: kind::Name },
}

impl KindArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        match self.command {
            KindCommand::List => {
                let kinds = studio.kinds()?;
                output::skipped(&kinds.broken);
                output::kind::looks_replaced(&kinds.usable);
                match self.context.json {
                    true => output::kind::listing_json(&kinds)?,
                    false => output::kind::listing_text(&kinds)?,
                }
            }
            KindCommand::Show { name } => {
                let stored = studio.kind(&name)?;
                output::kind::looks_replaced([&stored]);
                match self.context.json {
                    true => output::kind::shown_json(&stored)?,
                    false => output::kind::shown_text(&stored)?,
                }
            }
        }
        Ok(())
    }
}
