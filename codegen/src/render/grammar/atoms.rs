//! Lowers atoms and keyword arms from `grammar.toml`.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    ArmLowering, AtomArmIr, AtomDefIr, AtomEnumVariantIr, AtomShapeIr, AtomSkipIr, Fallibility,
    GroupedDiscardIr, InputBinding, SpanBinding, expr_uses_span, resolve_cfg, to_lower_snake,
};
use crate::{
    error::CodegenError,
    schema::grammar::{AtomSchema, AtomShape, AtomVariantSchema, ExtraEntrySchema},
};

pub(super) fn lower_atom(
    atom: &AtomSchema,
    cfgs: &BTreeMap<String, String>,
) -> Result<AtomDefIr, CodegenError> {
    let AtomSchema {
        name,
        doc,
        cfg,
        copy,
        shape: _,
        inner_ty: _,
        variants,
    } = atom;
    let cfg_expr = resolve_cfg(cfgs, cfg, "atom", name)?;
    let shape = lower_atom_shape(atom)?;
    let mut seen_kw = BTreeSet::new();
    let mut parse_arms = Vec::with_capacity(variants.len());
    let mut skip_bare = Vec::new();
    let mut skip_discards = Vec::new();
    let mut fallibility = Fallibility::Infallible;

    for var in variants {
        let keyword = &var.keyword;
        if !seen_kw.insert(keyword.as_str()) {
            return Err(CodegenError::DuplicateEntry {
                category: "keyword",
                name: keyword.clone(),
                context: format!("atom `{name}`"),
            });
        }
        let (variant, lowering, arm_fallibility) = lower_atom_arm(atom, var)?;
        fallibility = fallibility.join(arm_fallibility);
        match lowering.discard_expr() {
            Some(expr) => skip_discards.push((keyword.clone(), expr.to_owned())),
            None => skip_bare.push(keyword.clone()),
        }
        parse_arms.push(AtomArmIr {
            keyword: keyword.clone(),
            variant,
            lowering,
        });
    }

    let input_binding = if parse_arms.iter().any(|arm| arm.lowering.uses_input()) {
        InputBinding::Used
    } else {
        InputBinding::Unused
    };
    let skip = (!matches!(cfg.as_str(), "any_derive" | "all_struct" | "enum_str")).then(|| {
        let grouped_parse_arms = group_discards(skip_discards);
        let span_binding = if grouped_parse_arms
            .iter()
            .any(|group| expr_uses_span(&group.expr))
        {
            SpanBinding::Used
        } else {
            SpanBinding::Unused
        };
        let lower_name = to_lower_snake(name);
        AtomSkipIr {
            fn_name: format!("skip_{lower_name}"),
            span_binding,
            bare_keywords: skip_bare,
            grouped_parse_arms,
        }
    });

    Ok(AtomDefIr {
        name: name.clone(),
        doc: doc.clone(),
        cfg_expr,
        copy: *copy,
        shape,
        input_binding,
        fallibility,
        parse_arms,
        skip,
    })
}

fn lower_atom_shape(atom: &AtomSchema) -> Result<AtomShapeIr, CodegenError> {
    let AtomSchema {
        name: atom_name,
        doc: _,
        cfg: _,
        shape,
        inner_ty,
        copy: _,
        variants: schema_variants,
    } = atom;
    match shape {
        AtomShape::Wrapper => {
            let inner_ty = inner_ty.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "wrapper atom",
                owner: atom_name.clone(),
                field: "inner_ty",
            })?;
            Ok(AtomShapeIr::Wrapper { inner_ty })
        }
        AtomShape::Enum => {
            let mut variants = Vec::new();
            let mut seen_variants = BTreeSet::new();
            for AtomVariantSchema {
                keyword,
                variant,
                payload,
                parse: _,
                expr: _,
                returns_span: _,
            } in schema_variants
            {
                let variant_name = variant.clone().ok_or_else(|| CodegenError::MissingField {
                    subject: "enum atom keyword",
                    owner: format!("{atom_name}.{keyword}"),
                    field: "variant",
                })?;
                if seen_variants.insert(variant_name.clone()) {
                    variants.push(AtomEnumVariantIr {
                        name: variant_name,
                        payload: payload.clone(),
                    });
                }
            }
            Ok(AtomShapeIr::Enum { variants })
        }
    }
}

pub(super) fn group_discards(pairs: Vec<(String, String)>) -> Vec<GroupedDiscardIr> {
    let mut order: Vec<String> = Vec::new();
    let mut by_expr: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (kw, expr) in pairs {
        if !by_expr.contains_key(&expr) {
            order.push(expr.clone());
        }
        by_expr.entry(expr).or_default().push(kw);
    }
    order
        .into_iter()
        .filter_map(|expr| {
            let keywords = by_expr.remove(&expr)?;
            Some(GroupedDiscardIr { keywords, expr })
        })
        .collect()
}

fn lower_atom_arm(
    atom: &AtomSchema,
    entry: &AtomVariantSchema,
) -> Result<(Option<String>, ArmLowering, Fallibility), CodegenError> {
    let AtomSchema {
        name: atom_name,
        doc: _,
        cfg: _,
        shape,
        inner_ty: _,
        copy: _,
        variants: _,
    } = atom;
    let AtomVariantSchema {
        keyword,
        variant,
        expr,
        payload,
        parse,
        returns_span,
    } = entry;
    match shape {
        AtomShape::Wrapper => {
            let raw_expr = expr.as_deref().ok_or_else(|| CodegenError::MissingField {
                subject: "wrapper atom keyword",
                owner: format!("{atom_name}.{keyword}"),
                field: "expr",
            })?;
            let fallibility = Fallibility::from_expr(raw_expr);
            let lowering = if raw_expr.contains("input") {
                ArmLowering::ParseSingle {
                    expr: raw_expr.to_owned(),
                    boxed: false,
                    with_span: true,
                }
            } else {
                ArmLowering::InlineExpr(raw_expr.to_owned())
            };
            Ok((None, lowering, fallibility))
        }
        AtomShape::Enum => {
            let variant_name = variant.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "enum atom keyword",
                owner: format!("{atom_name}.{keyword}"),
                field: "variant",
            })?;
            match (payload, parse, *returns_span) {
                (Some(_), Some(parse_expr), true) => Ok((
                    Some(variant_name),
                    ArmLowering::ParseSpanned {
                        expr: parse_expr.clone(),
                        boxed: false,
                    },
                    Fallibility::from_expr(parse_expr),
                )),
                (Some(_), Some(parse_expr), false) if parse_expr.contains("input") => Ok((
                    Some(variant_name),
                    ArmLowering::ParseSingle {
                        expr: parse_expr.clone(),
                        boxed: false,
                        with_span: true,
                    },
                    Fallibility::from_expr(parse_expr),
                )),
                (Some(_), Some(parse_expr), false) => Ok((
                    Some(variant_name),
                    ArmLowering::InlineExpr(parse_expr.clone()),
                    Fallibility::from_expr(parse_expr),
                )),
                (None, _, _) => Ok((
                    Some(variant_name),
                    ArmLowering::UnitSpan,
                    Fallibility::Infallible,
                )),
                (Some(_), None, _) => Err(CodegenError::MissingField {
                    subject: "enum atom payload keyword",
                    owner: format!("{atom_name}.{keyword}"),
                    field: "parse",
                }),
            }
        }
    }
}

pub(super) fn lower_extra_arm(entry: &ExtraEntrySchema) -> (ArmLowering, Fallibility) {
    let ExtraEntrySchema {
        keyword: _,
        variant: _,
        payload,
        parse,
        boxed,
        no_span,
        returns_span,
        owner: _,
    } = entry;
    match (payload, parse, *no_span, *returns_span) {
        (Some(_), Some(parse_expr), true, _) => (
            ArmLowering::ParseSingle {
                expr: parse_expr.clone(),
                boxed: *boxed,
                with_span: false,
            },
            Fallibility::from_expr(parse_expr),
        ),
        (Some(_), Some(parse_expr), false, true) => (
            ArmLowering::ParseSpanned {
                expr: parse_expr.clone(),
                boxed: *boxed,
            },
            Fallibility::from_expr(parse_expr),
        ),
        (Some(_), Some(parse_expr), false, false) if parse_expr.contains("input") => (
            ArmLowering::ParseSingle {
                expr: parse_expr.clone(),
                boxed: *boxed,
                with_span: true,
            },
            Fallibility::from_expr(parse_expr),
        ),
        (Some(_), Some(parse_expr), false, false) => (
            ArmLowering::InlineExpr(parse_expr.clone()),
            Fallibility::from_expr(parse_expr),
        ),
        (None, _, _, _) | (Some(_), None, _, _) => (ArmLowering::UnitSpan, Fallibility::Infallible),
    }
}
