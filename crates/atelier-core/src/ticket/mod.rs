pub mod criteria;
pub mod fields;
pub mod history;
pub mod id;

use std::collections::BTreeSet;

use jiff::Timestamp;

use crate::document::Document;
use crate::ticket::criteria::Criteria;
use crate::ticket::fields::{Label, Priority, RepositoryName, Status, TicketFields, Title};
use crate::ticket::id::TicketId;

pub type Ticket = Document<TicketFields>;

#[derive(Debug, Clone)]
pub struct CreateArgs {
    pub title: Title,
    pub priority: Priority,
    pub labels: BTreeSet<Label>,
    pub repositories: BTreeSet<RepositoryName>,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct EditArgs {
    pub title: Option<Title>,
    pub priority: Option<Priority>,
    pub labels: Diff<Label>,
    pub repositories: Diff<RepositoryName>,
}

#[derive(Debug, Clone)]
pub struct Diff<T> {
    pub add: Vec<T>,
    pub remove: Vec<T>,
}

impl Ticket {
    pub(crate) fn draft(id: TicketId, created_at: Timestamp, args: CreateArgs) -> Self {
        Self {
            fields: TicketFields {
                id,
                title: args.title,
                status: Status::Draft,
                priority: args.priority,
                created_at,
                labels: args.labels,
                repositories: args.repositories,
                review: None,
                blockers: BTreeSet::new(),
                criteria: Criteria::default(),
            },
            body: args.body,
        }
    }

    pub(crate) fn mentions(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        let fields = &self.fields;
        let criteria = fields.criteria.items().iter();
        [fields.id.to_string(), fields.title.to_string()]
            .into_iter()
            .chain(fields.labels.iter().map(ToString::to_string))
            .chain(criteria.map(|criterion| criterion.text.to_string()))
            .any(|part| part.to_lowercase().contains(&text))
            || self.body.to_lowercase().contains(&text)
    }

    pub(crate) fn edit(&mut self, args: EditArgs) {
        if let Some(title) = args.title {
            self.fields.title = title;
        }
        if let Some(priority) = args.priority {
            self.fields.priority = priority;
        }
        args.labels.apply_to(&mut self.fields.labels);
        args.repositories.apply_to(&mut self.fields.repositories);
    }
}

impl<T: Ord> Diff<T> {
    fn apply_to(self, set: &mut BTreeSet<T>) {
        set.extend(self.add);
        for item in &self.remove {
            set.remove(item);
        }
    }
}
