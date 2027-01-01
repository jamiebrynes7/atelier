use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

use jiff::Timestamp;

use crate::domain::history::{Event, Kind, Transfer, last_holder};
use crate::domain::ticket::Home;
use crate::domain::title::Title;
use crate::domain::{agent, workstream};
use crate::paseo::labels::{Labels, StudioDirectory};
use crate::storage;
use crate::storage::change::Change;
use crate::studio::Studio;
use crate::studio::error::{StudioError, list};

#[derive(Debug)]
pub struct Conflict {
    pub own: workstream::Id,
    pub title: Result<Title, storage::error::Error>,
    pub left_out: Vec<storage::error::Error>,
}

impl Conflict {
    fn find(
        id: &workstream::Id,
        change: &Change<'_>,
        left_out: Vec<storage::error::Error>,
    ) -> Box<Self> {
        let found = change.workstream(id);
        Box::new(Self {
            own: id.clone(),
            title: found.map(|stored| stored.workstream.fields.title),
            left_out,
        })
    }
}

impl Display for Conflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.title {
            Ok(title) => write!(f, "{}, \"{title}\"", self.own)?,
            Err(reason) => write!(f, "{}, whose title could not be read ({reason})", self.own)?,
        }
        match &self.left_out[..] {
            [] => Ok(()),
            left_out => write!(
                f,
                ", going by all but what could not be read ({})",
                list(left_out)
            ),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Past {
    leases: Vec<PastLease>,
    left_out: Vec<storage::error::Error>,
}

#[derive(Debug)]
struct PastLease {
    at: Timestamp,
    is_held: bool,
    home: Home,
}

impl Past {
    pub(crate) fn of(thread: &agent::Id, change: &Change<'_>) -> Result<Self, StudioError> {
        let listing = change.histories()?;
        let line = with_predecessors(thread, &listing.histories);
        let leases = listing.histories.iter().filter_map(|(home, events)| {
            let mut newest_first = events.iter().rev();
            let last = newest_first.find(|event| {
                let holder = event.kind.new_holder();
                holder.is_some_and(|holder| line.contains(holder))
            })?;
            Some(PastLease {
                at: last.time,
                is_held: last_holder(events) == Some(thread),
                home: home.clone(),
            })
        });
        Ok(Self {
            leases: leases.collect(),
            left_out: listing.unreadable,
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.leases.is_empty()
    }

    pub(crate) fn workstream(&self) -> Option<&workstream::Id> {
        let in_workstreams = self
            .leases
            .iter()
            .filter(|lease| lease.home.workstream().is_some());
        let last = in_workstreams.max_by_key(|lease| (lease.is_held, lease.at))?;
        last.home.workstream()
    }

    pub(crate) fn left_out(self) -> Vec<storage::error::Error> {
        self.left_out
    }

    pub(crate) fn joining(
        self,
        home: &Home,
        change: &Change<'_>,
    ) -> Result<Membership, Box<Conflict>> {
        match (self.workstream(), home.workstream()) {
            (Some(own), Some(other)) if own != other => {
                let own = own.clone();
                Err(Conflict::find(&own, change, self.left_out))
            }
            _ => Ok(self.staying(home)),
        }
    }

    pub(crate) fn staying(self, home: &Home) -> Membership {
        Membership {
            workstream: self.workstream().or(home.workstream()).cloned(),
            left_out: self.left_out,
        }
    }
}

fn with_predecessors<'a>(
    thread: &'a agent::Id,
    histories: &'a [(Home, Vec<Event>)],
) -> BTreeSet<&'a agent::Id> {
    let events = histories.iter().flat_map(|(_, events)| events);
    let transfers: Vec<_> = events
        .filter_map(|event| match &event.kind {
            Kind::HandedOver(transfer) => Some(transfer),
            _ => None,
        })
        .collect();
    let mut line = BTreeSet::from([thread]);
    loop {
        let known = line.len();
        for Transfer { from, to } in &transfers {
            if line.contains(to) {
                line.insert(from);
            }
        }
        if line.len() == known {
            return line;
        }
    }
}

#[derive(Debug)]
pub(crate) struct Membership {
    workstream: Option<workstream::Id>,
    left_out: Vec<storage::error::Error>,
}

#[derive(Debug, Default)]
pub struct Caveats {
    pub left_out: Vec<storage::error::Error>,
    pub unlabelled: Option<Unlabelled>,
}

#[derive(Debug)]
pub struct Unlabelled {
    pub thread: agent::Id,
    pub reason: StudioError,
}

impl Unlabelled {
    pub fn is_lasting(&self) -> bool {
        matches!(&self.reason, StudioError::Labels(error) if error.is_lasting())
    }
}

impl Studio {
    pub(crate) fn studio_directory(&self) -> Result<StudioDirectory, StudioError> {
        Ok(self.storage.resolved_root()?.try_into()?)
    }

    pub(crate) fn label_member(&self, thread: &agent::Id, membership: Membership) -> Caveats {
        let Membership {
            workstream,
            left_out,
        } = membership;
        let labelled = self.studio_directory().and_then(|studio| {
            let labels = Labels::of_thread(&studio, workstream.as_ref());
            Ok(labels.set_on(thread)?)
        });
        Caveats {
            left_out,
            unlabelled: labelled.err().map(|reason| Unlabelled {
                thread: thread.clone(),
                reason,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lease(second: i64, is_held: bool, workstream: Option<&str>) -> PastLease {
        PastLease {
            at: Timestamp::from_second(second).unwrap(),
            is_held,
            home: workstream.map_or(Home::Inbox, |id| Home::Workstream(id.parse().unwrap())),
        }
    }

    #[test]
    fn a_lease_still_held_counts_before_one_that_ended_and_then_the_last() {
        for (leases, expected) in [
            (vec![], None),
            (vec![lease(1, true, None)], None),
            (
                vec![lease(1, false, Some("w-a")), lease(2, true, None)],
                Some("w-a"),
            ),
            (
                vec![lease(2, false, Some("w-a")), lease(1, true, Some("w-b"))],
                Some("w-b"),
            ),
            (
                vec![lease(2, false, Some("w-a")), lease(1, false, Some("w-b"))],
                Some("w-a"),
            ),
        ] {
            let past = Past {
                leases,
                left_out: Vec::new(),
            };
            let found = past.workstream().map(ToString::to_string);
            assert_eq!(found.as_deref(), expected, "{past:?}");
        }
    }
}
