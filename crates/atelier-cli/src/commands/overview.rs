use clap::Args;

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct OverviewArgs {
    #[command(flatten)]
    context: Context,
}

impl OverviewArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let overview = self.context.open_studio()?.overview()?;
        output::skipped(&overview.unreadable);
        match self.context.json {
            true => output::overview::json(&overview)?,
            false => output::overview::text(&overview)?,
        }
        Ok(())
    }
}
