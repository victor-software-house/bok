//! Checks for shared names on a builder.

use std::collections::BTreeMap;

use syn::{Error, Result};

use super::{BuilderSpec, BuilderTarget};
use crate::attr::{combine_error, prefixed_ident, raw_stem};
use crate::defaults::MacroDefaults;
use crate::setter::SetterStrategy;

/// Fails when two generated methods share a name.
pub(super) fn validate_method_collisions(spec: &BuilderSpec) -> Result<()> {
    let mut builder_methods: BTreeMap<String, String> = BTreeMap::new();
    let mut errors: Option<Error> = None;
    let finish_name = raw_stem(&spec.finish_fn);
    builder_methods.insert(finish_name, String::from("finish method"));

    if let BuilderTarget::Struct(target) = &spec.target
        && let Some(to_builder) = &target.to_builder_fn
        && raw_stem(&spec.start_fn) == raw_stem(to_builder)
    {
        combine_error(
            &mut errors,
            Error::new(
                to_builder.span(),
                format!(
                    "`to_builder_fn` `{to_builder}` collides with `start_fn` `{}`",
                    spec.start_fn
                ),
            ),
        );
    }

    let naming = &MacroDefaults::get().naming;
    for field in &spec.fields {
        if field.is_skipped() {
            continue;
        }
        let span = field.ident.span();
        let primary = match prefixed_ident(&spec.prefix, &field.stem, span) {
            Ok(id) => raw_stem(&id),
            Err(err) => {
                combine_error(&mut errors, err);
                continue;
            }
        };
        let mut names = vec![(primary, format!("setter for `{}`", field.ident))];
        match &field.setter {
            SetterStrategy::Flag | SetterStrategy::NestedOption(_) => {
                names.push((
                    format!("{}{}", naming.clear_prefix, field.stem),
                    format!("clear setter for `{}`", field.ident),
                ));
            }
            SetterStrategy::Optional {
                inner: _,
                conversion: _,
            } => {
                names.push((
                    format!("{}{}", naming.clear_prefix, field.stem),
                    format!("clear setter for `{}`", field.ident),
                ));
                names.push((
                    format!("{}{}", naming.maybe_prefix, field.stem),
                    format!("optional setter for `{}`", field.ident),
                ));
            }
            SetterStrategy::Skip
            | SetterStrategy::Nested(_)
            | SetterStrategy::Iter { mode: _, shape: _ }
            | SetterStrategy::CustomWith(_)
            | SetterStrategy::Direct {
                ty: _,
                conversion: _,
            } => {}
        }
        for (method_name, role) in names {
            if let Some(existing) = builder_methods.get(&method_name) {
                combine_error(
                    &mut errors,
                    Error::new(
                        span,
                        format!(
                            "generated builder method `{method_name}` ({role}) collides with {existing}; rename the field or set `finish_fn`"
                        ),
                    ),
                );
            } else {
                builder_methods.insert(method_name, role);
            }
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok(())
}
