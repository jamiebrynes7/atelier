use std::time::Duration;

use atelier_core::clock::SystemClock;
use atelier_core::studio::waiting::IgnoredFields;
use clap::Args;
use jiff::SignedDuration;

use crate::commands::{Context, calling_thread};
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct WaitArgs {
    #[command(flatten)]
    context: Context,
    #[arg(
        long,
        value_name = "DURATION",
        value_parser = duration,
        help = "Return without events after this long, such as 115m, 90s or 2h; time asleep counts"
    )]
    timeout: Option<Duration>,
}

impl WaitArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let studio = self.context.open_studio()?;
        let thread = calling_thread()?.ok_or(Failure::OutsidePaseo)?;
        let waited = studio.wait(&thread, self.timeout, &SystemClock::start())?;
        output::skipped(&waited.unreadable);
        output::unreachable(&waited.unreachable);
        for IgnoredFields { run, fields } in &waited.ignored {
            let fields = fields.join(", ");
            eprintln!("atelier: ignored fields in the report of {run}: {fields}");
        }
        for kept in &waited.kept {
            let (run, workspace, reason) = (&kept.run, &kept.workspace, &kept.reason);
            eprintln!("atelier: kept the workspace {workspace} of {run}: {reason}");
        }
        match self.context.json {
            true => output::wait::json(&waited)?,
            false => output::wait::text(&waited)?,
        }
        Ok(waited.mark_returned()?)
    }
}

fn duration(text: &str) -> Result<Duration, String> {
    let duration: SignedDuration = text
        .parse()
        .map_err(|error: jiff::Error| error.to_string())?;
    Duration::try_from(duration).map_err(|_| "a timeout can't be negative".to_owned())
}
