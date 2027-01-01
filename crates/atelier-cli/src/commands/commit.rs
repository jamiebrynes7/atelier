use std::path::PathBuf;

use clap::Args;

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct CommitArgs {
    #[command(flatten)]
    context: Context,
    #[arg(
        required = true,
        help = "Edited files: ticket.md, outcome.md, workstream.md, a spec, atelier.toml, config.toml, brief.md, or a file in instructions/ or kinds/<name>/"
    )]
    files: Vec<PathBuf>,
}

impl CommitArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let committed = self.context.open_studio()?.commit_edits(&self.files)?;
        match (self.context.json, committed.is_empty()) {
            (true, _) => output::committed_json(&committed)?,
            (false, true) => output::line("no edits to commit")?,
            (false, false) => {
                for path in committed {
                    output::line(&format!("committed {}", path.display()))?;
                }
            }
        }
        Ok(())
    }
}
