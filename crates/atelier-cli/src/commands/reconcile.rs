use atelier_core::studio::reconciling::Correction;
use clap::Args;

use crate::commands::Context;
use crate::failure::Failure;
use crate::output;

#[derive(Args)]
pub(crate) struct ReconcileArgs {
    #[command(flatten)]
    context: Context,
}

impl ReconcileArgs {
    pub(crate) fn run(self) -> Result<(), Failure> {
        let reconciled = self.context.open_studio()?.reconcile()?;
        output::reconciling::trouble(&reconciled);
        for correction in &reconciled.corrections {
            if let Correction::Closed { cleaning, .. } = correction {
                output::unfinished(cleaning);
            }
        }
        match self.context.json {
            true => output::reconciling::json(&reconciled)?,
            false => output::reconciling::text(&reconciled)?,
        }
        match reconciled.is_complete() {
            true => Ok(()),
            false => Err(Failure::NotReconciled),
        }
    }
}
