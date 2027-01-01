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

impl Provider {
    fn modes_strictest_first(&self) -> &'static [&'static str] {
        match self.0.as_str() {
            "claude" => &[
                "plan",
                "default",
                "acceptEdits",
                "auto",
                "bypassPermissions",
            ],
            _ => &[],
        }
    }
}

text_type!(Model, "a model");

text_type!(Thinking, "a thinking level");

text_type!(PermissionMode, "a permission mode");

impl PermissionMode {
    pub(crate) fn is_at_least_as_strict_as(&self, other: &Self, provider: &Provider) -> bool {
        let modes = provider.modes_strictest_first();
        let place = |mode: &Self| modes.iter().position(|known| *known == mode.0);
        match (place(self), place(other)) {
            (Some(mode), Some(other)) => mode <= other,
            _ => self == other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_whose_strictness_is_not_known_only_matches_itself() {
        let strict = |mode: &str, other: &str, provider: &str| {
            let [mode, other] = [mode, other].map(|mode| mode.parse::<PermissionMode>().unwrap());
            mode.is_at_least_as_strict_as(&other, &provider.parse().unwrap())
        };
        for (mode, other, provider, expected) in [
            ("plan", "auto", "claude", true),
            ("auto", "auto", "claude", true),
            ("auto", "acceptEdits", "claude", false),
            ("bypassPermissions", "auto", "claude", false),
            ("new", "bypassPermissions", "claude", false),
            ("plan", "new", "claude", false),
            ("new", "new", "claude", true),
            ("plan", "auto", "codex", false),
            ("auto", "auto", "codex", true),
        ] {
            let found = strict(mode, other, provider);
            assert_eq!(found, expected, "{mode} for {other} of {provider}");
        }
    }
}
