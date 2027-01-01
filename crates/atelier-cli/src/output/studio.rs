use std::io::{self, Write};

use atelier_core::domain::settings::Settings;
use atelier_core::domain::{capture, worker};
use serde::Serialize;

use crate::output::{json, or_not_set};

#[derive(Serialize)]
struct SettingsJson<'a> {
    worker: &'a worker::Settings,
    capture: &'a capture::Settings,
}

pub(crate) fn settings_json(Settings { worker, capture }: &Settings) -> io::Result<()> {
    json(&SettingsJson { worker, capture })
}

pub(crate) fn settings_text(Settings { worker, capture }: &Settings) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "worker")?;
    writeln!(out, "  provider:        {}", or_not_set(&worker.provider))?;
    writeln!(out, "  model:           {}", or_not_set(&worker.model))?;
    let mode = or_not_set(&worker.permission_mode);
    writeln!(out, "  permission mode: {mode}")?;
    writeln!(out, "capture")?;
    writeln!(out, "  provider:        {}", or_not_set(&capture.provider))?;
    writeln!(out, "  model:           {}", or_not_set(&capture.model))
}
