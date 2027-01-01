use crate::domain::agent;
use crate::domain::title::Title;
use crate::domain::worker::{self, Thinking};
use crate::paseo::PATIENCE;
use crate::paseo::inspect::Inspected;
use crate::paseo::labels::StudioDirectory;
use crate::paseo::listing::Listing;
use crate::paseo::workspace::Workspace;
use crate::studio::error::StudioError;
use crate::studio::replacing::Condition;

#[derive(Debug)]
pub(in crate::studio) struct Predecessor {
    pub(super) id: agent::Id,
    pub(in crate::studio) condition: Condition,
    pub(super) title: Option<Title>,
    pub(super) settings: worker::Settings,
    pub(super) thinking: Option<Thinking>,
    pub(super) workspace: Option<Workspace>,
    pub(super) studio: Option<StudioDirectory>,
}

impl Predecessor {
    pub(in crate::studio) fn of(thread: &agent::Id) -> Result<Self, StudioError> {
        let inspected = match Inspected::of(thread, PATIENCE) {
            Err(error) if error.is_agent_not_found() => return Ok(Self::deleted(thread)),
            inspected => inspected?,
        };
        let place = Listing::of_all_agents()?.place_of(thread)?;
        if place.is_worker {
            return Err(StudioError::WorkerNotAThread(thread.clone()));
        }
        let mut active = Workspace::all()?.into_iter();
        Ok(Self {
            id: thread.clone(),
            condition: match inspected.archived {
                true => Condition::Archived,
                false => Condition::Live,
            },
            title: inspected.title(),
            thinking: inspected.thinking(),
            settings: inspected.settings(),
            workspace: active.find(|workspace| Some(&workspace.id) == place.workspace.as_ref()),
            studio: place.studio,
        })
    }

    fn deleted(thread: &agent::Id) -> Self {
        Self {
            id: thread.clone(),
            condition: Condition::Deleted,
            title: None,
            settings: worker::Settings::default(),
            thinking: None,
            workspace: None,
            studio: None,
        }
    }

    pub(in crate::studio) fn check_studio(
        &self,
        studio: &StudioDirectory,
    ) -> Result<(), StudioError> {
        match &self.studio {
            Some(other) if other != studio => Err(StudioError::ThreadOfAnotherStudio {
                thread: self.id.clone(),
                studio: other.clone(),
            }),
            _ => Ok(()),
        }
    }
}
