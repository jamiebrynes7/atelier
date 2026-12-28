use crate::domain::title::Title;
use crate::domain::workstream::{self, Workstream};
use crate::domain::{ticket, workstream::Closing};
use crate::storage::error::Unreadable;
use crate::storage::place::Scope;
use crate::storage::workstream::Stored;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::{Edited, TicketFilter, now};

#[derive(Debug, Default)]
pub struct WorkstreamListing {
    pub workstreams: Vec<ListedWorkstream>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug)]
pub struct ListedWorkstream {
    pub stored: Stored,
    pub open_tickets: Vec<ticket::Id>,
}

impl Studio {
    pub fn add_workstream(&self, title: Title, body: String) -> Result<Stored, StudioError> {
        let mut change = self.storage.begin()?;
        let id = change.unused_workstream_id()?;
        let message = format!("workstream: add {id} {title}");
        change.save_workstream(Workstream {
            fields: workstream::Fields {
                id: id.clone(),
                title,
                status: workstream::Status::Open,
                created_at: now()?,
            },
            body,
        });
        change.commit(&message)?;
        self.workstream(&id)
    }

    pub fn rename_workstream(
        &self,
        id: &workstream::Id,
        title: Title,
    ) -> Result<(Stored, Edited), StudioError> {
        let mut change = self.storage.begin()?;
        let stored = change.workstream(id)?;
        if stored.workstream.fields.title == title {
            return Ok((stored, Edited::Unchanged));
        }
        let mut workstream = stored.workstream;
        workstream.fields.title = title;
        change.save_workstream(workstream);
        change.commit(&format!("workstream: rename {id}"))?;
        Ok((self.workstream(id)?, Edited::Changed))
    }

    pub fn close_workstream(
        &self,
        id: &workstream::Id,
        closing: Closing,
    ) -> Result<Stored, StudioError> {
        let mut change = self.storage.begin()?;
        let mut workstream = change.workstream(id)?.workstream;
        let status = workstream.fields.status;
        if status.is_closed() {
            return Err(StudioError::WorkstreamClosed {
                id: id.clone(),
                status,
            });
        }
        let tickets = self.storage.open_tickets_in(id)?;
        if !tickets.is_empty() {
            return Err(StudioError::OpenTickets {
                id: id.clone(),
                tickets,
            });
        }
        workstream.fields.status = closing.into();
        let message = format!("workstream: mark {id} {}", workstream.fields.status);
        change.save_workstream(workstream);
        change.commit(&message)?;
        self.workstream(id)
    }

    pub fn reopen_workstream(&self, id: &workstream::Id) -> Result<Stored, StudioError> {
        let mut change = self.storage.begin()?;
        let mut workstream = change.workstream(id)?.workstream;
        if !workstream.fields.status.is_closed() {
            return Err(StudioError::WorkstreamNotClosed(id.clone()));
        }
        workstream.fields.status = workstream::Status::Open;
        change.save_workstream(workstream);
        change.commit(&format!("workstream: reopen {id}"))?;
        self.workstream(id)
    }

    pub fn workstream(&self, id: &workstream::Id) -> Result<Stored, StudioError> {
        Ok(self.storage.workstream(id)?)
    }

    pub fn workstreams(&self, include_archived: bool) -> Result<WorkstreamListing, StudioError> {
        let scope = match include_archived {
            true => Scope::Everywhere,
            false => Scope::Open,
        };
        let listing = self.storage.workstreams(scope)?;
        let tickets = self.tickets(&TicketFilter::default())?.tickets;
        let mut workstreams: Vec<_> = listing
            .workstreams
            .into_iter()
            .map(|stored| ListedWorkstream {
                open_tickets: tickets
                    .iter()
                    .filter(|ticket| {
                        ticket.ticket.home.workstream() == Some(&stored.workstream.fields.id)
                    })
                    .map(|ticket| ticket.ticket.fields.id.clone())
                    .collect(),
                stored,
            })
            .collect();
        workstreams.sort_by(|a, b| {
            let (a, b) = (&a.stored.workstream.fields, &b.stored.workstream.fields);
            (a.created_at, &a.id).cmp(&(b.created_at, &b.id))
        });
        Ok(WorkstreamListing {
            workstreams,
            unreadable: listing.unreadable,
        })
    }
}
