use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};

use thiserror::Error;

use crate::beans::criteria::Section;
use crate::beans::{self, Bean};
use crate::domain::criteria::Criteria;
use crate::domain::history::{self, Event, Kind};
use crate::domain::kind::BuiltIn;
use crate::domain::repository::Name;
use crate::domain::ticket::{self, Home, Label, Ticket};
use crate::domain::workstream::{self, Workstream};
use crate::domain::{id, kind, text};
use crate::storage;
use crate::studio::Studio;
use crate::studio::error::StudioError;
use crate::studio::tickets::now;

#[derive(Debug, Default)]
pub struct Summary {
    pub already_imported: usize,
    pub workstreams: BTreeMap<beans::Status, usize>,
    pub tickets: BTreeMap<beans::Status, usize>,
    pub priorities: BTreeMap<beans::Priority, usize>,
    pub labels: BTreeMap<Label, usize>,
    pub in_workstreams: usize,
    pub in_inbox: usize,
    pub criteria_moved: usize,
    pub criteria_left: Vec<beans::Id>,
    pub notes: Vec<(beans::Id, Note)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Parent { id: beans::Id, kind: beans::Type },
    MissingParent(beans::Id),
    BlockedByEpic(beans::Id),
    EpicBlockedBy(beans::Id),
    BlockedByMissing(beans::Id),
    BlocksMissing(beans::Id),
    EpicPriority(beans::Priority),
    EpicTag(Label),
}

impl Display for Note {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parent { id, kind } => write!(f, "Parent: {id} ({kind})"),
            Self::MissingParent(id) => write!(f, "Parent: {id} (no such bean)"),
            Self::BlockedByEpic(id) => write!(f, "Blocked by: {id} (epic)"),
            Self::EpicBlockedBy(id) => write!(f, "Blocked by: {id}"),
            Self::BlockedByMissing(id) => write!(f, "Blocked by: {id} (no such bean)"),
            Self::BlocksMissing(id) => write!(f, "Blocks: {id} (no such bean)"),
            Self::EpicPriority(priority) => write!(f, "Priority: {priority}"),
            Self::EpicTag(tag) => write!(f, "Tag: {tag}"),
        }
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Beans(#[from] beans::Error),
    #[error(transparent)]
    Id(#[from] id::Invalid),
    #[error(transparent)]
    Label(#[from] text::Invalid),
    #[error("these ids already belong to something else: {}", list(.0))]
    Taken(Vec<beans::Id>),
    #[error("{epic} is an epic under the epic {parent}, and workstreams do not nest")]
    NestedEpic { epic: beans::Id, parent: beans::Id },
    #[error("{0} is its own ancestor")]
    CircularParent(beans::Id),
    #[error("these beans wait for each other: {}", list(.0))]
    CircularBlockers(Vec<beans::Id>),
}

fn list(ids: &[beans::Id]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl Studio {
    pub fn preview_import(&self, repository: &Name) -> Result<Summary, StudioError> {
        Ok(self.plan_import(repository)?.summary)
    }

    pub fn import_beans(&self, repository: &Name) -> Result<Summary, StudioError> {
        let mut change = self.storage.begin()?;
        let plan = self.plan_import(repository)?;
        if plan.workstreams.is_empty() && plan.tickets.is_empty() {
            return Ok(plan.summary);
        }
        let time = now()?;
        for workstream in plan.workstreams {
            change.save_workstream(workstream);
        }
        for ticket in plan.tickets {
            let kind = Kind::Imported(history::Import {
                repository: repository.clone(),
            });
            change.record(ticket.id.clone(), Event { time, kind });
            change.save_ticket(ticket);
        }
        change.commit(&format!("repository: import the beans of {repository}"))?;
        Ok(plan.summary)
    }

    fn plan_import(&self, repository: &Name) -> Result<Plan, StudioError> {
        let project = self.storage.repository(repository)?.repository;
        let checkout = self.checkout_of(&project)?;
        let source = Source::new(Bean::all_in(checkout.path()).map_err(Error::from)?)?;
        let present = self.already_imported(&source, repository)?;
        let mut closed_epics = BTreeSet::new();
        for (id, bean) in source.beans.iter().filter(|(_, bean)| bean.is_epic()) {
            let status = match present.contains(id) {
                true => {
                    let id = id.to_string().parse().map_err(Error::from)?;
                    self.storage.workstream(&id)?.workstream.fields.status
                }
                false => bean.fields.status.into(),
            };
            if status.is_closed() {
                closed_epics.insert(id);
            }
        }
        let mut plan = Plan::default();
        plan.summary.already_imported = present.len();
        for (id, bean) in &source.beans {
            if present.contains(id) {
                continue;
            }
            match bean.is_epic() {
                true => plan.add_workstream(&source, id, bean)?,
                false => plan.add_ticket(&source, id, bean, &closed_epics, repository)?,
            }
        }
        Ok(plan)
    }

    fn already_imported(
        &self,
        source: &Source,
        repository: &Name,
    ) -> Result<BTreeSet<beans::Id>, StudioError> {
        let mut present = BTreeSet::new();
        let mut taken = Vec::new();
        for (id, bean) in &source.beans {
            let ticket = id.to_string().parse().map_err(Error::from)?;
            let ticket = match self.storage.ticket(&ticket) {
                Ok(_) => Some(self.storage.history(&ticket)?),
                Err(storage::error::Error::UnknownTicket(_)) => None,
                Err(error) => return Err(error.into()),
            };
            let workstream = id.to_string().parse().map_err(Error::from)?;
            let workstream = match self.storage.workstream(&workstream) {
                Ok(stored) => Some(stored.workstream),
                Err(storage::error::Error::UnknownWorkstream(_)) => None,
                Err(error) => return Err(error.into()),
            };
            let is_same = match (ticket, workstream) {
                (None, None) => continue,
                (Some(history), None) => {
                    !bean.is_epic()
                        && history.events.iter().any(|event| match &event.kind {
                            Kind::Imported(import) => import.repository == *repository,
                            _ => false,
                        })
                }
                (None, Some(workstream)) => {
                    bean.is_epic() && workstream.fields.created_at == bean.fields.created_at
                }
                (Some(_), Some(_)) => false,
            };
            match is_same {
                true => drop(present.insert(id.clone())),
                false => taken.push(id.clone()),
            }
        }
        match taken.is_empty() {
            true => Ok(present),
            false => Err(Error::Taken(taken).into()),
        }
    }
}

#[derive(Debug)]
struct Source {
    beans: BTreeMap<beans::Id, Bean>,
    blockers: BTreeMap<beans::Id, BTreeSet<beans::Id>>,
}

impl Source {
    fn new(beans: BTreeMap<beans::Id, Bean>) -> Result<Self, Error> {
        let mut blockers: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for (id, bean) in &beans {
            let blocked_by = bean.fields.blocked_by.iter().cloned();
            blockers.entry(id.clone()).or_default().extend(blocked_by);
            for blocked in &bean.fields.blocking {
                let entry = blockers.entry(blocked.clone()).or_default();
                entry.insert(id.clone());
            }
        }
        let source = Self { beans, blockers };
        for (id, bean) in &source.beans {
            let epic = source.epic_above(id)?;
            if let (true, Some(parent)) = (bean.is_epic(), epic) {
                return Err(Error::NestedEpic {
                    epic: id.clone(),
                    parent: parent.clone(),
                });
            }
        }
        source.check_blockers()?;
        Ok(source)
    }

    fn epic_above(&self, id: &beans::Id) -> Result<Option<&beans::Id>, Error> {
        let mut seen = BTreeSet::from([id]);
        let mut next = self.parent_of(id);
        while let Some(parent) = next {
            if !seen.insert(parent) {
                return Err(Error::CircularParent(parent.clone()));
            }
            if self.is_epic(parent) {
                return Ok(Some(parent));
            }
            next = self.parent_of(parent);
        }
        Ok(None)
    }

    fn parent_of(&self, id: &beans::Id) -> Option<&beans::Id> {
        self.beans.get(id)?.fields.parent.as_ref()
    }

    fn is_epic(&self, id: &beans::Id) -> bool {
        self.beans.get(id).is_some_and(Bean::is_epic)
    }

    fn blockers_of(&self, id: &beans::Id) -> impl Iterator<Item = &beans::Id> {
        self.blockers.get(id).into_iter().flatten()
    }

    fn check_blockers(&self) -> Result<(), Error> {
        let mut settled = BTreeSet::new();
        for start in self.beans.keys().filter(|id| !self.is_epic(id)) {
            let mut path: Vec<(&beans::Id, Vec<&beans::Id>)> = Vec::new();
            let mut entering = Some(start);
            loop {
                if let Some(id) = entering.take() {
                    if let Some(index) = path.iter().position(|(seen, _)| *seen == id) {
                        let circle = path[index..].iter().map(|(id, _)| (*id).clone());
                        return Err(Error::CircularBlockers(circle.collect()));
                    }
                    if !settled.contains(id) {
                        let blockers = self.blockers_of(id).filter(|id| !self.is_epic(id));
                        path.push((id, blockers.collect()));
                    }
                }
                let Some((id, blockers)) = path.last_mut() else {
                    break;
                };
                match blockers.pop() {
                    Some(blocker) => entering = Some(blocker),
                    None => {
                        settled.insert(*id);
                        path.pop();
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Plan {
    workstreams: Vec<Workstream>,
    tickets: Vec<Ticket>,
    summary: Summary,
}

impl Plan {
    fn add_workstream(
        &mut self,
        source: &Source,
        id: &beans::Id,
        bean: &Bean,
    ) -> Result<(), Error> {
        let fields = &bean.fields;
        let mut notes = Vec::new();
        if let Some(parent) = &fields.parent {
            notes.push(parent_note(source, parent));
        }
        for blocker in source.blockers_of(id) {
            notes.push(match source.beans.contains_key(blocker) {
                true => Note::EpicBlockedBy(blocker.clone()),
                false => Note::BlockedByMissing(blocker.clone()),
            });
        }
        notes.extend(missing_blocked(source, bean));
        if fields.priority != beans::Priority::Normal {
            notes.push(Note::EpicPriority(fields.priority));
        }
        notes.extend(fields.tags.iter().cloned().map(Note::EpicTag));

        *self.summary.workstreams.entry(fields.status).or_default() += 1;
        self.workstreams.push(Workstream {
            id: id.to_string().parse()?,
            fields: workstream::Fields {
                title: fields.title.clone(),
                status: fields.status.into(),
                created_at: fields.created_at,
            },
            body: with_notes(bean.body.clone(), &notes),
        });
        self.note(id, notes);
        Ok(())
    }

    fn add_ticket(
        &mut self,
        source: &Source,
        id: &beans::Id,
        bean: &Bean,
        closed_epics: &BTreeSet<&beans::Id>,
        repository: &Name,
    ) -> Result<(), Error> {
        let fields = &bean.fields;
        let status = ticket::Status::from(fields.status);
        let epic = source
            .epic_above(id)?
            .filter(|epic| status.is_closed() || !closed_epics.contains(epic));
        let mut notes = Vec::new();
        if let Some(parent) = &fields.parent
            && epic != Some(parent)
        {
            notes.push(parent_note(source, parent));
        }
        let mut blockers = BTreeSet::new();
        for blocker in source.blockers_of(id) {
            match source.beans.get(blocker).map(Bean::is_epic) {
                Some(false) => drop(blockers.insert(blocker.to_string().parse()?)),
                Some(true) => notes.push(Note::BlockedByEpic(blocker.clone())),
                None => notes.push(Note::BlockedByMissing(blocker.clone())),
            }
        }
        notes.extend(missing_blocked(source, bean));
        let mut labels = fields.tags.clone();
        labels.insert(fields.kind.to_string().parse()?);
        let mut criteria = Criteria::default();
        let mut body = bean.body.clone();
        if !status.is_closed() {
            match Section::find(&bean.body) {
                Section::Missing => {}
                Section::Mixed => self.summary.criteria_left.push(id.clone()),
                Section::Checkboxes {
                    criteria: found,
                    rest,
                } => {
                    self.summary.criteria_moved += 1;
                    body = rest;
                    for text in found {
                        criteria.add(text);
                    }
                }
            }
        }

        let summary = &mut self.summary;
        *summary.tickets.entry(fields.status).or_default() += 1;
        *summary.priorities.entry(fields.priority).or_default() += 1;
        for label in &labels {
            *summary.labels.entry(label.clone()).or_default() += 1;
        }
        let home = match epic {
            Some(epic) => {
                summary.in_workstreams += 1;
                Home::Workstream(epic.to_string().parse()?)
            }
            None => {
                summary.in_inbox += 1;
                Home::Inbox
            }
        };
        self.tickets.push(Ticket {
            id: id.to_string().parse()?,
            home,
            fields: ticket::Fields {
                title: fields.title.clone(),
                status,
                priority: fields.priority.into(),
                created_at: fields.created_at,
                labels,
                repositories: BTreeSet::from([repository.clone()]),
                review: None,
                kind: imported_kind(fields.kind, status),
                blockers,
                lease: None,
                criteria,
            },
            body: with_notes(body, &notes),
        });
        self.note(id, notes);
        Ok(())
    }

    fn note(&mut self, id: &beans::Id, notes: Vec<Note>) {
        let notes = notes.into_iter().map(|note| (id.clone(), note));
        self.summary.notes.extend(notes);
    }
}

fn imported_kind(bean: beans::Type, status: ticket::Status) -> Option<kind::Name> {
    match bean {
        beans::Type::Bug => Some(BuiltIn::Bug.into()),
        beans::Type::Feature => Some(BuiltIn::Feature.into()),
        beans::Type::Milestone | beans::Type::Epic | beans::Type::Task => {
            (!status.is_closed()).then(|| BuiltIn::Idea.into())
        }
    }
}

fn parent_note(source: &Source, parent: &beans::Id) -> Note {
    match source.beans.get(parent) {
        Some(bean) => Note::Parent {
            id: parent.clone(),
            kind: bean.fields.kind,
        },
        None => Note::MissingParent(parent.clone()),
    }
}

fn missing_blocked<'a>(source: &'a Source, bean: &'a Bean) -> impl Iterator<Item = Note> + 'a {
    let blocked = bean.fields.blocking.iter();
    blocked
        .filter(|blocked| !source.beans.contains_key(blocked))
        .cloned()
        .map(Note::BlocksMissing)
}

fn with_notes(mut body: String, notes: &[Note]) -> String {
    if notes.is_empty() {
        return body;
    }
    body.truncate(body.trim_end().len());
    if !body.is_empty() {
        body.push_str("\n\n");
    }
    body.push_str("## From beans\n\n");
    for note in notes {
        body.push_str(&format!("- {note}\n"));
    }
    body
}
