//! Renders `crates/macros/src/syntax/defaults/generated.rs` from
//! [`DefaultsSchema`].

use askama::Template;

use super::render_template;
use crate::error::CodegenError;
use crate::schema::defaults::DefaultsSchema;

#[derive(Template)]
#[template(path = "defaults.rs.j2", escape = "none")]
struct DefaultsTemplate<'a> {
    schema: &'a DefaultsSchema,
}

/// Renders `crates/macros/src/syntax/defaults/generated.rs`.
pub(crate) fn render_defaults(schema: &DefaultsSchema) -> Result<String, CodegenError> {
    render_template("defaults.rs.j2", DefaultsTemplate { schema })
}
