//! Grammar lowering and chunking for `grammar.toml`.

use std::collections::{BTreeMap, BTreeSet};

use super::atoms::{build_extra_arm, group_discards};
use super::{
    AtomChunkIr, AtomRefIr, ExtraArmIr, ExtraChunkIr, Fallibility, GrammarIr, GrammarVariantIr,
    ScopeArmIr, UnscopedRejectIr, join_str_patterns, opt_str_pattern, resolve_cfg, to_lower_snake,
    to_screaming_snake, uses_input_param, uses_span_arg,
};
use crate::error::CodegenError;
use crate::grammar_schema::{
    AtomRefSchema, AtomSchema, ExtraEntrySchema, GrammarDefSchema, ScopeEntrySchema,
};

const ATOM_CHUNK_SIZE: usize = 5;
const EXTRA_CHUNK_SIZE: usize = 5;

struct GrammarLowerState<'a> {
    grammar: &'a str,
    effective_owner: &'a str,
    cfgs: &'a BTreeMap<String, String>,
    seen_keywords: BTreeSet<String>,
    expected_keywords: Vec<String>,
    variants: Vec<GrammarVariantIr>,
    scopes: Vec<ScopeArmIr>,
    atom_refs: Vec<AtomRefIr>,
    extras: Vec<ExtraArmIr>,
    narrow_item_cfgs: Vec<String>,
}

impl<'a> GrammarLowerState<'a> {
    fn new(grammar: &'a str, effective_owner: &'a str, cfgs: &'a BTreeMap<String, String>) -> Self {
        Self {
            grammar,
            effective_owner,
            cfgs,
            seen_keywords: BTreeSet::new(),
            expected_keywords: Vec::new(),
            variants: Vec::new(),
            scopes: Vec::new(),
            atom_refs: Vec::new(),
            extras: Vec::new(),
            narrow_item_cfgs: Vec::new(),
        }
    }

    fn record_keyword(&mut self, keyword: &str) -> Result<(), CodegenError> {
        if !self.seen_keywords.insert(keyword.to_owned()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate keyword `{keyword}` in grammar `{}`",
                self.grammar
            )));
        }
        Ok(())
    }

    fn item_cfg(&mut self, owner_key: &str) -> Result<Option<String>, CodegenError> {
        if owner_key == self.effective_owner || is_superset_cfg(owner_key, self.effective_owner) {
            return Ok(None);
        }
        let expr = resolve_cfg(self.cfgs, owner_key)?;
        self.narrow_item_cfgs.push(expr.clone());
        Ok(Some(expr))
    }

    fn add_scopes(&mut self, scopes: &[ScopeEntrySchema]) -> Result<(), CodegenError> {
        for scope in scopes {
            self.record_keyword(&scope.keyword)?;
            self.expected_keywords.push(scope.keyword.clone());
            let item_cfg = self.item_cfg(&scope.owner)?;
            self.variants.push(GrammarVariantIr {
                name: scope.variant.clone(),
                ty: format!("Vec<{}>", scope.inner),
                cfg_expr: item_cfg.clone(),
            });
            self.scopes.push(ScopeArmIr {
                keyword: scope.keyword.clone(),
                parse_expr: format!("parse_scope_list::<{}>(input)?", scope.inner),
                construct_expr: format!("Self::{}(parsed)", scope.variant),
                owner_cfg_expr: item_cfg,
            });
        }
        Ok(())
    }

    fn add_atoms(
        &mut self,
        refs: &[AtomRefSchema],
        atoms: &BTreeMap<&str, &AtomSchema>,
        atom_fallibility: &BTreeMap<&str, Fallibility>,
    ) -> Result<(), CodegenError> {
        for atom_ref in refs {
            let atom = *atoms.get(atom_ref.atom.as_str()).ok_or_else(|| {
                CodegenError::InvalidSchema(format!(
                    "grammar `{}` references unknown atom `{}`",
                    self.grammar, atom_ref.atom
                ))
            })?;
            let item_cfg = self.item_cfg(&atom.cfg)?;
            let atom_cfg_expr = resolve_cfg(self.cfgs, &atom.cfg)?;
            let fallibility = atom_fallibility
                .get(atom.name.as_str())
                .copied()
                .unwrap_or(Fallibility::Infallible);
            let kws: Vec<String> = atom.variants.iter().map(|v| v.keyword.clone()).collect();
            for kw in &kws {
                self.record_keyword(kw)?;
                self.expected_keywords.push(kw.clone());
            }
            self.variants.push(GrammarVariantIr {
                name: atom_ref.variant.clone(),
                ty: atom.name.clone(),
                cfg_expr: item_cfg.clone(),
            });
            self.atom_refs.push(AtomRefIr {
                atom: atom.name.clone(),
                skip_fn: format!("skip_{}", to_lower_snake(&atom.name)),
                variant: atom_ref.variant.clone(),
                kw_pattern: join_str_patterns(&kws),
                item_cfg_expr: item_cfg,
                atom_cfg_expr,
                always_active: matches!(atom.cfg.as_str(), "any_derive" | "enum_str"),
                fallibility,
            });
        }
        Ok(())
    }

    fn add_extras(&mut self, extras: &[ExtraEntrySchema]) -> Result<(), CodegenError> {
        let mut seen_variants = BTreeSet::new();
        for extra in extras {
            self.record_keyword(&extra.keyword)?;
            self.expected_keywords.push(extra.keyword.clone());
            let extra_owner = extra.owner.as_deref().unwrap_or(self.effective_owner);
            let item_cfg = self.item_cfg(extra_owner)?;
            if seen_variants.insert(extra.variant.clone()) {
                let ty = match (&extra.payload, extra.boxed, extra.no_span) {
                    (Some(payload), true, true) => format!("Box<{payload}>"),
                    (Some(payload), true, false) => format!("Box<{payload}>, Span"),
                    (Some(payload), false, true) => payload.clone(),
                    (Some(payload), false, false) => format!("{payload}, Span"),
                    (None, _, _) => String::from("Span"),
                };
                self.variants.push(GrammarVariantIr {
                    name: extra.variant.clone(),
                    ty,
                    cfg_expr: item_cfg.clone(),
                });
            }
            let lowered = build_extra_arm(extra);
            self.extras.push(ExtraArmIr {
                keyword: extra.keyword.clone(),
                parse_stmt: lowered.parse_stmt,
                discard_stmt: lowered.discard_stmt,
                construct_expr: lowered.construct_expr,
                owner_cfg_expr: item_cfg,
                fallibility: lowered.fallibility,
            });
        }
        Ok(())
    }
}

pub(super) fn lower_grammar(
    def: &GrammarDefSchema,
    atoms: &BTreeMap<&str, &AtomSchema>,
    atom_fallibility: &BTreeMap<&str, Fallibility>,
    cfgs: &BTreeMap<String, String>,
) -> Result<GrammarIr, CodegenError> {
    let cfg_expr = resolve_cfg(cfgs, &def.cfg)?;
    let effective_owner_key = def.owner.as_deref().unwrap_or(def.cfg.as_str());
    let narrow_owner_cfg = def
        .owner
        .as_deref()
        .filter(|owner| *owner != def.cfg)
        .map(|owner| resolve_cfg(cfgs, owner))
        .transpose()?;

    let mut state = GrammarLowerState::new(&def.name, effective_owner_key, cfgs);
    state.add_scopes(&def.scopes)?;
    state.add_atoms(&def.atoms, atoms, atom_fallibility)?;
    state.add_extras(&def.extras)?;

    let mut reject_unscoped = Vec::with_capacity(def.reject_unscoped_affixes.len());
    for rej in &def.reject_unscoped_affixes {
        for kw in &rej.keywords {
            state.record_keyword(kw)?;
        }
        reject_unscoped.push(UnscopedRejectIr {
            pattern: join_str_patterns(&rej.keywords),
            help: rej.help.clone(),
        });
    }
    if def.reject_ambiguous_builder_affix {
        state.record_keyword("prefix")?;
        state.record_keyword("no_prefix")?;
    }
    for kw in &def.reject_struct_only {
        state.record_keyword(kw)?;
    }

    state.narrow_item_cfgs.sort();
    state.narrow_item_cfgs.dedup();
    let inactive_cfg = match state.narrow_item_cfgs.as_slice() {
        [] => None,
        [only] => Some(format!("not({only})")),
        many => Some(format!("not(all({}))", many.join(", "))),
    };

    Ok(GrammarIr {
        const_name: format!("{}_EXPECTED", to_screaming_snake(&def.name)),
        name: def.name.clone(),
        doc: def.doc.clone(),
        cfg_expr,
        narrow_owner_cfg,
        inactive_cfg,
        target_lit: def.target.clone(),
        expected_keywords: state.expected_keywords,
        variants: state.variants,
        scopes: state.scopes,
        atom_chunks: chunk_atoms(state.atom_refs),
        extra_chunks: chunk_extras(state.extras),
        reject_nested_pattern: opt_str_pattern(&def.reject_nested_scopes),
        reject_ambiguous_builder_affix: def.reject_ambiguous_builder_affix,
        reject_struct_only_pattern: opt_str_pattern(&def.reject_struct_only),
        reject_unscoped,
    })
}

fn chunk_atoms(refs: Vec<AtomRefIr>) -> Vec<AtomChunkIr> {
    let mut chunks = Vec::new();
    let mut iter = refs.into_iter().peekable();
    let mut index = 0usize;
    while iter.peek().is_some() {
        let slice: Vec<AtomRefIr> = iter.by_ref().take(ATOM_CHUNK_SIZE).collect();
        let fallibility = slice
            .iter()
            .fold(Fallibility::Infallible, |acc, r| acc.join(r.fallibility));
        chunks.push(AtomChunkIr {
            index,
            fallibility,
            refs: slice,
        });
        index += 1;
    }
    chunks
}

fn chunk_extras(extras: Vec<ExtraArmIr>) -> Vec<ExtraChunkIr> {
    let mut chunks = Vec::new();
    let mut iter = extras.into_iter().peekable();
    let mut index = 0usize;
    while iter.peek().is_some() {
        let arms: Vec<ExtraArmIr> = iter.by_ref().take(EXTRA_CHUNK_SIZE).collect();
        let fallibility = arms
            .iter()
            .fold(Fallibility::Infallible, |acc, a| acc.join(a.fallibility));
        let uses_span = arms.iter().any(|a| {
            a.parse_stmt.as_deref().is_some_and(uses_span_arg) || uses_span_arg(&a.construct_expr)
        });
        let has_unconditional_span = arms.iter().any(|a| {
            a.owner_cfg_expr.is_none()
                && (a.parse_stmt.as_deref().is_some_and(uses_span_arg)
                    || uses_span_arg(&a.construct_expr))
        });
        let span_param = if uses_span { "span" } else { "_span" };
        let needs_span_guard = uses_span && !has_unconditional_span;
        let input_param = if arms
            .iter()
            .any(|a| a.parse_stmt.as_deref().is_some_and(uses_input_param))
        {
            "input"
        } else {
            "_input"
        };

        let mut bare_keywords = Vec::new();
        let mut discards = Vec::new();
        for arm in &arms {
            match &arm.discard_stmt {
                Some(stmt) => discards.push((arm.keyword.clone(), stmt.clone())),
                None => bare_keywords.push(arm.keyword.clone()),
            }
        }
        let placeholder_grouped_arms = group_discards(discards);
        let placeholder_span_param = if placeholder_grouped_arms
            .iter()
            .any(|g| uses_span_arg(&g.discard_stmt))
        {
            "span"
        } else {
            "_span"
        };
        let placeholder_input_param = if placeholder_grouped_arms
            .iter()
            .any(|g| uses_input_param(&g.discard_stmt))
        {
            "input"
        } else {
            "_input"
        };

        chunks.push(ExtraChunkIr {
            index,
            span_param,
            input_param,
            needs_span_guard,
            placeholder_span_param,
            placeholder_input_param,
            fallibility,
            arms,
            placeholder_bare_pattern: opt_str_pattern(&bare_keywords),
            placeholder_grouped_arms,
        });
        index += 1;
    }
    chunks
}

fn is_superset_cfg(atom_cfg: &str, grammar_owner: &str) -> bool {
    matches!(
        (atom_cfg, grammar_owner),
        ("any_derive", _)
            | (
                "all_struct",
                "with"
                    | "getters"
                    | "builder"
                    | "defaults"
                    | "partial"
                    | "setters"
                    | "const_derives"
                    | "default_impl_derives"
                    | "with_or_getters"
                    | "suffix_derives"
                    | "with_getters_builder"
                    | "field_vis_derives",
            )
            | (
                "field_vis_derives",
                "with"
                    | "getters"
                    | "builder"
                    | "partial"
                    | "setters"
                    | "with_or_getters"
                    | "suffix_derives"
                    | "with_getters_builder",
            )
            | (
                "with_getters_builder",
                "with" | "getters" | "builder" | "setters",
            )
            | ("setters", "with" | "builder")
            | ("const_derives", "with" | "builder" | "defaults")
            | ("default_impl_derives", "builder" | "defaults" | "partial")
            | ("with_or_getters", "with" | "getters" | "partial")
            | ("suffix_derives", "getters" | "partial")
            | ("conv_derives", "with" | "builder" | "defaults" | "setters")
            | ("getter_view_derives", "getters" | "builder")
    )
}
