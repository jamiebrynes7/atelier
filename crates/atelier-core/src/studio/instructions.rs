use crate::domain::instructions::{Instructions, Name, Template, Values};
use crate::storage::instructions::{Text, filled};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub(crate) struct Templates {
    work: Template,
    asking: Template,
}

impl Templates {
    pub(crate) fn fill(&self, values: &Values<'_>) -> Result<Instructions, StudioError> {
        Ok(Instructions {
            work: filled(&self.work, values)?,
            asking: filled(&self.asking, values)?,
        })
    }
}

impl Studio {
    pub fn instructions(&self, name: Name) -> Result<Text, StudioError> {
        Ok(self.storage.instructions(name)?)
    }

    pub(crate) fn templates(&self, work: Name) -> Result<Templates, StudioError> {
        Ok(Templates {
            work: self.storage.template(work)?,
            asking: self.storage.template(Name::AskingTheUser)?,
        })
    }
}
