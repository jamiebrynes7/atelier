use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub provider: Option<Provider>,
    pub model: Option<Model>,
    pub permission_mode: Option<PermissionMode>,
}

impl Settings {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn or(self, defaults: Self) -> Self {
        Self {
            provider: self.provider.or(defaults.provider),
            model: self.model.or(defaults.model),
            permission_mode: self.permission_mode.or(defaults.permission_mode),
        }
    }
}

text_type!(Provider, "a provider");

text_type!(Model, "a model");

text_type!(PermissionMode, "a permission mode");
