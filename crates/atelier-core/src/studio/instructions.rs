use crate::domain::instructions::{Instructions, KindOfWork, Name, Scope, Template, Values};
use crate::domain::kind::{self, Kind, Work};
use crate::storage::instructions::{Named, Text};
use crate::studio::Studio;
use crate::studio::error::StudioError;

#[derive(Debug)]
pub(crate) struct Templates {
    kind: Option<TemplateOfKind>,
    work: Named,
    asking: Named,
}

impl Templates {
    pub(crate) fn fill(&self, values: &Values<'_>) -> Result<Instructions, StudioError> {
        let kind = self.kind.as_ref();
        Ok(Instructions {
            kind: kind.map(|kind| kind.fill(values)).transpose()?,
            work: self.work.fill(values)?,
            asking: self.asking.fill(values)?,
        })
    }
}

#[derive(Debug)]
struct TemplateOfKind {
    name: kind::Name,
    template: Template,
}

impl TemplateOfKind {
    fn of(kind: &Kind) -> Result<Option<Self>, StudioError> {
        let Some(Work {
            delivers,
            text: Some(text),
        }) = &kind.work
        else {
            return Ok(None);
        };
        let name = kind.name.clone();
        match Template::parse(Scope::from(*delivers), text.clone()) {
            Ok(template) => Ok(Some(Self { name, template })),
            Err(reason) => Err(StudioError::WorkText { kind: name, reason }),
        }
    }

    fn fill(&self, values: &Values<'_>) -> Result<KindOfWork, StudioError> {
        let name = self.name.clone();
        match self.template.fill(values) {
            Ok(text) => Ok(KindOfWork { name, text }),
            Err(reason) => Err(StudioError::WorkText { kind: name, reason }),
        }
    }
}

impl Studio {
    pub fn instructions(&self, name: Name) -> Result<Text, StudioError> {
        Ok(self.storage.instructions(name)?)
    }

    pub(crate) fn templates(
        &self,
        kind: Option<&Kind>,
        work: Name,
    ) -> Result<Templates, StudioError> {
        Ok(Templates {
            kind: kind.map(TemplateOfKind::of).transpose()?.flatten(),
            work: self.storage.template(work)?,
            asking: self.storage.template(Name::AskingTheUser)?,
        })
    }
}
