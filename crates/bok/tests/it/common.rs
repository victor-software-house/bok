//! Shared `insta` and `rstest` helpers for `bok` integration tests.

use insta::Settings;
use insta::internals::SettingsBindDropGuard;
use rstest::{Context, fixture};

/// Binds clean module-free snapshot settings for the enclosing test scope.
#[fixture]
pub(crate) fn it_snapshots() -> SettingsBindDropGuard {
    let mut settings = Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind_to_scope()
}

/// Derives per-case snapshot settings from an `rstest` [`Context`].
#[cfg(any(
    feature = "builder",
    feature = "enum-str",
    feature = "getter",
    feature = "defaults-toml"
))]
pub(crate) fn case_settings(ctx: &Context) -> Settings {
    let mut settings = Settings::clone_current();
    if let Some(desc) = ctx.description {
        settings.set_snapshot_suffix(desc);
    }
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings
}
