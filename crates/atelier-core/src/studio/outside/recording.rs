use std::collections::BTreeMap;

use crate::domain::ticket;
use crate::storage::change::Change;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::outside::{Dossier, Failure, Found, Source};

#[derive(Debug, Default)]
pub(crate) struct Recording {
    pub(crate) recorded: Vec<Found>,
    pub(crate) failures: Vec<Failure>,
}

impl Studio {
    pub(crate) fn record_outside(&self, found: Vec<Found>, dossiers: &[Dossier]) -> Recording {
        let mut recording = Recording::default();
        let mut unrecorded: BTreeMap<ticket::Id, Vec<Found>> = BTreeMap::new();
        for found in found {
            let ticket = &found.run.ticket;
            let Some(dossier) = dossiers.iter().find(|dossier| dossier.ticket == *ticket) else {
                continue;
            };
            if !found.still_counts(dossier.runs()) {
                continue;
            }
            match dossier.has_recorded(&found.event) {
                true => recording.recorded.push(found),
                false => unrecorded.entry(ticket.clone()).or_default().push(found),
            }
        }
        if !unrecorded.is_empty() {
            let change = self.storage.begin().map_err(StudioError::from);
            match change.and_then(|change| self.record_new(change, unrecorded)) {
                Ok(new) => {
                    recording.recorded.extend(new.recorded);
                    recording.failures.extend(new.failures);
                }
                Err(reason) => recording
                    .failures
                    .push(Failure::new(Source::Studio, reason)),
            }
        }
        recording
    }

    pub(crate) fn record_unrecorded(
        &self,
        change: Change<'_>,
        mut found: Vec<Found>,
        dossier: &Dossier,
    ) -> Result<Recording, StudioError> {
        found.retain(|found| {
            found.still_counts(dossier.runs()) && !dossier.has_recorded(&found.event)
        });
        match found.is_empty() {
            true => Ok(Recording::default()),
            false => self.record_new(change, BTreeMap::from([(dossier.ticket.clone(), found)])),
        }
    }

    fn record_new(
        &self,
        mut change: Change<'_>,
        unrecorded: BTreeMap<ticket::Id, Vec<Found>>,
    ) -> Result<Recording, StudioError> {
        let mut recording = Recording::default();
        let mut runs = Vec::new();
        for (ticket, found) in unrecorded {
            let checked = change.check_recordable(&ticket).and_then(|()| {
                Ok((
                    self.storage.history(&ticket)?,
                    self.storage.runs_of(&ticket)?,
                ))
            });
            let (mut known, stored) = match checked {
                Ok((history, stored)) => (history.events, stored),
                Err(reason) => {
                    let source = Source::Ticket(ticket);
                    recording.failures.push(Failure::new(source, reason));
                    continue;
                }
            };
            for found in found {
                if !found.still_counts(stored.iter().map(|stored| (&stored.id, &stored.run))) {
                    continue;
                }
                if !found.event.is_in(&known) {
                    change.record(ticket.clone(), found.event.clone());
                    known.push(found.event.clone());
                    runs.push(found.run.to_string());
                }
                recording.recorded.push(found);
            }
        }
        if !runs.is_empty() {
            runs.sort();
            runs.dedup();
            let runs = runs.join(", ");
            change.commit(&format!("run: record what happened to {runs}"))?;
        }
        Ok(recording)
    }
}
