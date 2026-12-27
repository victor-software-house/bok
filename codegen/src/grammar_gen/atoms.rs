//! Atom and arm lowering for `grammar.toml`.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    AtomArmIr, AtomDefIr, AtomEnumVariantIr, AtomShapeIr, AtomSkipIr, Fallibility,
    GroupedDiscardIr, join_str_patterns, opt_str_pattern, resolve_cfg, to_lower_snake,
    uses_input_param, uses_span_arg,
};
use crate::error::CodegenError;
use crate::grammar_schema::{AtomSchema, AtomVariantSchema, ExtraEntrySchema};

pub(super) struct LoweredArm {
    pub(super) parse_stmt: Option<String>,
    pub(super) discard_stmt: Option<String>,
    pub(super) construct_expr: String,
    pub(super) fallibility: Fallibility,
}

pub(super) fn lower_atom(
    atom: &AtomSchema,
    cfgs: &BTreeMap<String, String>,
) -> Result<AtomDefIr, CodegenError> {
    let cfg_expr = resolve_cfg(cfgs, &atom.cfg)?;
    let shape = lower_atom_shape(atom)?;
    let mut seen_kw = BTreeSet::new();
    let mut parse_arms = Vec::with_capacity(atom.variants.len());
    let mut skip_bare = Vec::new();
    let mut skip_discards = Vec::new();
    let mut fallibility = Fallibility::Infallible;

    for var in &atom.variants {
        if !seen_kw.insert(var.keyword.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate keyword `{}` inside atom `{}`",
                var.keyword, atom.name
            )));
        }
        let lowered = build_self_atom_arm(atom, var)?;
        fallibility = fallibility.join(lowered.fallibility);
        match lowered.discard_stmt {
            Some(stmt) => skip_discards.push((var.keyword.clone(), stmt)),
            None => skip_bare.push(var.keyword.clone()),
        }
        parse_arms.push(AtomArmIr {
            keyword: var.keyword.clone(),
            parse_stmt: lowered.parse_stmt,
            construct_expr: lowered.construct_expr,
        });
    }

    let input_param = if parse_arms
        .iter()
        .any(|arm| arm.parse_stmt.as_deref().is_some_and(uses_input_param))
    {
        "input"
    } else {
        "_input"
    };

    let skip = (!matches!(atom.cfg.as_str(), "any_derive" | "enum_str")).then(|| {
        let grouped_parse_arms = group_discards(skip_discards);
        let span_param = if grouped_parse_arms
            .iter()
            .any(|g| uses_span_arg(&g.discard_stmt))
        {
            "span"
        } else {
            "_span"
        };
        AtomSkipIr {
            fn_name: format!("skip_{}", to_lower_snake(&atom.name)),
            span_param,
            bare_pattern: opt_str_pattern(&skip_bare),
            grouped_parse_arms,
        }
    });

    Ok(AtomDefIr {
        name: atom.name.clone(),
        doc: atom.doc.clone(),
        cfg_expr,
        derive_attr: if atom.copy { "#[derive(Clone, Copy)]" } else { "#[derive(Clone)]" },
        shape,
        input_param,
        fallibility,
        parse_arms,
        skip,
    })
}

fn lower_atom_shape(atom: &AtomSchema) -> Result<AtomShapeIr, CodegenError> {
    match atom.shape.as_str() {
        "wrapper" => {
            let inner_ty = atom.inner_ty.clone().ok_or_else(|| {
                CodegenError::InvalidSchema(format!(
                    "wrapper atom `{}` requires `inner_ty`",
                    atom.name
                ))
            })?;
            Ok(AtomShapeIr::Wrapper { inner_ty })
        }
        "enum" => {
            let mut variants = Vec::new();
            let mut seen_variants = BTreeSet::new();
            for var in &atom.variants {
                let name = var.variant.clone().ok_or_else(|| {
                    CodegenError::InvalidSchema(format!(
                        "enum atom `{}` keyword `{}` requires `variant`",
                        atom.name, var.keyword
                    ))
                })?;
                if seen_variants.insert(name.clone()) {
                    variants.push(AtomEnumVariantIr {
                        name,
                        payload: var.payload.clone(),
                    });
                }
            }
            Ok(AtomShapeIr::Enum { variants })
        }
        other => Err(CodegenError::InvalidSchema(format!(
            "unknown atom shape `{other}` on `{}`",
            atom.name
        ))),
    }
}

pub(super) fn group_discards(pairs: Vec<(String, String)>) -> Vec<GroupedDiscardIr> {
    let mut order: Vec<String> = Vec::new();
    let mut by_stmt: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (kw, stmt) in pairs {
        if !by_stmt.contains_key(&stmt) {
            order.push(stmt.clone());
        }
        by_stmt.entry(stmt).or_default().push(kw);
    }
    order
        .into_iter()
        .filter_map(|stmt| {
            let kws = by_stmt.remove(&stmt)?;
            Some(GroupedDiscardIr {
                pattern: join_str_patterns(&kws),
                discard_stmt: stmt,
            })
        })
        .collect()
}

fn build_self_atom_arm(
    atom: &AtomSchema,
    var: &AtomVariantSchema,
) -> Result<LoweredArm, CodegenError> {
    if atom.shape == "wrapper" {
        let expr = var.expr.as_deref().ok_or_else(|| {
            CodegenError::InvalidSchema(format!(
                "wrapper atom `{}` keyword `{}` requires `expr`",
                atom.name, var.keyword
            ))
        })?;
        let fallibility = Fallibility::from_expr(expr);
        if uses_input_param(expr) {
            return Ok(LoweredArm {
                parse_stmt: Some(format!("let parsed = {expr};")),
                discard_stmt: Some(format!("{};", unwrap_discard_expr(expr))),
                construct_expr: String::from("Self(parsed, span)"),
                fallibility,
            });
        }
        return Ok(LoweredArm {
            parse_stmt: None,
            discard_stmt: None,
            construct_expr: format!("Self({expr}, span)"),
            fallibility,
        });
    }

    let inner_variant = var.variant.as_deref().ok_or_else(|| {
        CodegenError::InvalidSchema(format!(
            "enum atom `{}` keyword `{}` requires `variant`",
            atom.name, var.keyword
        ))
    })?;
    match (&var.payload, &var.parse, var.returns_span) {
        (Some(_), Some(parse), true) => Ok(LoweredArm {
            parse_stmt: Some(format!("let (parsed, parsed_span) = {parse};")),
            discard_stmt: Some(format!("{};", unwrap_discard_expr(parse))),
            construct_expr: format!("Self::{inner_variant}(parsed, parsed_span)"),
            fallibility: Fallibility::from_expr(parse),
        }),
        (Some(_), Some(parse), false) if uses_input_param(parse) => Ok(LoweredArm {
            parse_stmt: Some(format!("let parsed = {parse};")),
            discard_stmt: Some(format!("{};", unwrap_discard_expr(parse))),
            construct_expr: format!("Self::{inner_variant}(parsed, span)"),
            fallibility: Fallibility::from_expr(parse),
        }),
        (Some(_), Some(parse), false) => Ok(LoweredArm {
            parse_stmt: None,
            discard_stmt: None,
            construct_expr: format!("Self::{inner_variant}({parse}, span)"),
            fallibility: Fallibility::from_expr(parse),
        }),
        (None, _, _) => Ok(LoweredArm {
            parse_stmt: None,
            discard_stmt: None,
            construct_expr: format!("Self::{inner_variant}(span)"),
            fallibility: Fallibility::Infallible,
        }),
        (Some(_), None, _) => Err(CodegenError::InvalidSchema(format!(
            "enum atom `{}` keyword `{}` has `payload` without `parse`",
            atom.name, var.keyword
        ))),
    }
}

pub(super) fn build_extra_arm(extra: &ExtraEntrySchema) -> LoweredArm {
    let wrap_val = |expr: &str| {
        if extra.boxed { format!("Box::new({expr})") } else { expr.to_owned() }
    };
    match (
        &extra.payload,
        &extra.parse,
        extra.no_span,
        extra.returns_span,
    ) {
        (Some(_), Some(parse), true, _) => LoweredArm {
            parse_stmt: Some(format!("let parsed = {parse};")),
            discard_stmt: Some(format!("{};", unwrap_discard_expr(parse))),
            construct_expr: format!("Self::{}({})", extra.variant, wrap_val("parsed")),
            fallibility: Fallibility::from_expr(parse),
        },
        (Some(_), Some(parse), false, true) => LoweredArm {
            parse_stmt: Some(format!("let (parsed, parsed_span) = {parse};")),
            discard_stmt: Some(format!("{};", unwrap_discard_expr(parse))),
            construct_expr: format!(
                "Self::{}({}, parsed_span)",
                extra.variant,
                wrap_val("parsed")
            ),
            fallibility: Fallibility::from_expr(parse),
        },
        (Some(_), Some(parse), false, false) if uses_input_param(parse) => LoweredArm {
            parse_stmt: Some(format!("let parsed = {parse};")),
            discard_stmt: Some(format!("{};", unwrap_discard_expr(parse))),
            construct_expr: format!("Self::{}({}, span)", extra.variant, wrap_val("parsed")),
            fallibility: Fallibility::from_expr(parse),
        },
        (Some(_), Some(parse), false, false) => LoweredArm {
            parse_stmt: None,
            discard_stmt: None,
            construct_expr: format!("Self::{}({}, span)", extra.variant, wrap_val(parse)),
            fallibility: Fallibility::from_expr(parse),
        },
        (None, _, _, _) | (Some(_), None, _, _) => LoweredArm {
            parse_stmt: None,
            discard_stmt: None,
            construct_expr: format!("Self::{}(span)", extra.variant),
            fallibility: Fallibility::Infallible,
        },
    }
}

fn unwrap_discard_expr(expr: &str) -> &str {
    expr.strip_prefix("PrefixPolicy::Custom(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(expr)
}
