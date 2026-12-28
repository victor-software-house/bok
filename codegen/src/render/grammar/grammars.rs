//! Lowers and chunks grammars from `grammar.toml`.

use std::collections::{BTreeMap, BTreeSet};

use super::atoms::{group_discards, lower_extra_arm};
use super::{
    AtomChunkIr, AtomRefIr, ExtraArmIr, ExtraChunkIr, Fallibility, GrammarIr, GrammarVariantIr,
    InputBinding, ScopeArmIr, SpanBinding, UnscopedRejectIr, VariantFieldsIr, expr_uses_span,
    resolve_cfg, to_lower_snake, to_screaming_snake,
};
use crate::error::CodegenError;
use crate::schema::grammar::{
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
            let grammar = self.grammar;
            return Err(CodegenError::DuplicateEntry {
                category: "keyword",
                name: keyword.to_owned(),
                context: format!("grammar `{grammar}`"),
            });
        }
        Ok(())
    }

    fn item_cfg(&mut self, owner_key: &str) -> Result<Option<String>, CodegenError> {
        if owner_key == self.effective_owner || is_superset_cfg(owner_key, self.effective_owner) {
            return Ok(None);
        }
        let expr = resolve_cfg(self.cfgs, owner_key, "grammar", self.grammar)?;
        self.narrow_item_cfgs.push(expr.clone());
        Ok(Some(expr))
    }

    fn add_scopes(&mut self, scopes: &[ScopeEntrySchema]) -> Result<(), CodegenError> {
        for scope in scopes {
            self.record_keyword(&scope.keyword)?;
            self.expected_keywords.push(scope.keyword.clone());
            let item_cfg = self.item_cfg(&scope.owner)?;
            let fields = if scope.allow_bare {
                VariantFieldsIr::OptionalScopeList(scope.inner.clone())
            } else {
                VariantFieldsIr::ScopeList(scope.inner.clone())
            };
            self.variants.push(GrammarVariantIr {
                name: scope.variant.clone(),
                fields,
                cfg_expr: item_cfg.clone(),
            });
            self.scopes.push(ScopeArmIr {
                keyword: scope.keyword.clone(),
                variant: scope.variant.clone(),
                inner: scope.inner.clone(),
                allow_bare: scope.allow_bare,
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
        for AtomRefSchema {
            atom: atom_name,
            variant,
        } in refs
        {
            let atom = *atoms
                .get(atom_name.as_str())
                .ok_or_else(|| CodegenError::UnknownAtom {
                    grammar: self.grammar.to_owned(),
                    atom: atom_name.clone(),
                })?;
            let item_cfg = self.item_cfg(&atom.cfg)?;
            let atom_cfg_expr = resolve_cfg(self.cfgs, &atom.cfg, "atom", &atom.name)?;
            let fallibility = atom_fallibility
                .get(atom.name.as_str())
                .copied()
                .unwrap_or(Fallibility::Infallible);
            let keywords: Vec<String> = atom.variants.iter().map(|v| v.keyword.clone()).collect();
            for kw in &keywords {
                self.record_keyword(kw)?;
                self.expected_keywords.push(kw.clone());
            }
            self.variants.push(GrammarVariantIr {
                name: variant.clone(),
                fields: VariantFieldsIr::Single(atom.name.clone()),
                cfg_expr: item_cfg.clone(),
            });
            let lower_atom_name = to_lower_snake(&atom.name);
            self.atom_refs.push(AtomRefIr {
                atom: atom.name.clone(),
                skip_fn: format!("skip_{lower_atom_name}"),
                variant: variant.clone(),
                keywords,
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
                let fields = match (&extra.payload, extra.boxed, extra.no_span) {
                    (Some(payload), true, true) => VariantFieldsIr::Boxed(payload.clone()),
                    (Some(payload), true, false) => VariantFieldsIr::BoxedSpanned(payload.clone()),
                    (Some(payload), false, true) => VariantFieldsIr::Single(payload.clone()),
                    (Some(payload), false, false) => VariantFieldsIr::Spanned(payload.clone()),
                    (None, _, _) => VariantFieldsIr::SpanOnly,
                };
                self.variants.push(GrammarVariantIr {
                    name: extra.variant.clone(),
                    fields,
                    cfg_expr: item_cfg.clone(),
                });
            }
            let (lowering, fallibility) = lower_extra_arm(extra);
            self.extras.push(ExtraArmIr {
                keyword: extra.keyword.clone(),
                variant: extra.variant.clone(),
                lowering,
                owner_cfg_expr: item_cfg,
                fallibility,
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
    let cfg_expr = resolve_cfg(cfgs, &def.cfg, "grammar", &def.name)?;
    let effective_owner_key = def.owner.as_deref().unwrap_or(def.cfg.as_str());
    let narrow_owner_cfg = def
        .owner
        .as_deref()
        .filter(|owner| *owner != def.cfg)
        .map(|owner| resolve_cfg(cfgs, owner, "grammar", &def.name))
        .transpose()?;

    let mut state = GrammarLowerState::new(&def.name, effective_owner_key, cfgs);
    state.add_scopes(&def.scopes)?;
    state.add_atoms(&def.atoms, atoms, atom_fallibility)?;
    state.add_extras(&def.extras)?;

    let mut reject_unscoped = Vec::with_capacity(def.reject_unscoped.len());
    for rej in &def.reject_unscoped {
        for kw in &rej.keywords {
            state.record_keyword(kw)?;
        }
        reject_unscoped.push(UnscopedRejectIr {
            keywords: rej.keywords.clone(),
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
        many => {
            let joined = many.join(", ");
            Some(format!("not(all({joined}))"))
        }
    };

    let screaming_name = to_screaming_snake(&def.name);
    Ok(GrammarIr {
        const_name: format!("{screaming_name}_EXPECTED"),
        name: def.name.clone(),
        doc: def.doc.clone(),
        cfg_expr,
        narrow_owner_cfg,
        inactive_cfg,
        target_lit: def.target.clone(),
        expected_keywords: state.expected_keywords,
        variants: state.variants,
        scopes: state.scopes,
        scopes_span: if def.scopes.iter().any(|scope| scope.allow_bare) {
            SpanBinding::Guarded
        } else {
            SpanBinding::Unused
        },
        atom_chunks: chunk_atoms(state.atom_refs),
        extra_chunks: chunk_extras(state.extras),
        reject_nested_scopes: def.reject_nested_scopes.clone(),
        reject_ambiguous_builder_affix: def.reject_ambiguous_builder_affix,
        reject_struct_only: def.reject_struct_only.clone(),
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
        let uses_span = arms.iter().any(|a| a.lowering.uses_span());
        let has_unconditional_span = arms
            .iter()
            .any(|a| a.owner_cfg_expr.is_none() && a.lowering.uses_span());
        let active_span = match (uses_span, has_unconditional_span) {
            (false, _) => SpanBinding::Unused,
            (true, true) => SpanBinding::Used,
            (true, false) => SpanBinding::Guarded,
        };
        let active_input = if arms.iter().any(|a| a.lowering.uses_input()) {
            InputBinding::Used
        } else {
            InputBinding::Unused
        };

        let mut bare_keywords = Vec::new();
        let mut discards = Vec::new();
        for arm in &arms {
            match arm.lowering.discard_expr() {
                Some(expr) => discards.push((arm.keyword.clone(), expr.to_owned())),
                None => bare_keywords.push(arm.keyword.clone()),
            }
        }
        let placeholder_grouped_arms = group_discards(discards);
        let placeholder_span = if placeholder_grouped_arms
            .iter()
            .any(|g| expr_uses_span(&g.expr))
        {
            SpanBinding::Used
        } else {
            SpanBinding::Unused
        };
        let placeholder_input = if placeholder_grouped_arms
            .iter()
            .any(|g| g.expr.contains("input"))
        {
            InputBinding::Used
        } else {
            InputBinding::Unused
        };

        chunks.push(ExtraChunkIr {
            index,
            active_span,
            active_input,
            placeholder_span,
            placeholder_input,
            fallibility,
            arms,
            placeholder_bare_keywords: bare_keywords,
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
                    | "getter"
                    | "builder"
                    | "defaults"
                    | "partial"
                    | "setters"
                    | "const_derives"
                    | "default_impl_derives"
                    | "with_or_getter"
                    | "suffix_derives"
                    | "with_getter_builder"
                    | "field_vis_derives",
            )
            | (
                "field_vis_derives",
                "with"
                    | "getter"
                    | "builder"
                    | "partial"
                    | "setters"
                    | "with_or_getter"
                    | "suffix_derives"
                    | "with_getter_builder",
            )
            | (
                "with_getter_builder",
                "with" | "getter" | "builder" | "setters",
            )
            | ("setters", "with" | "builder")
            | ("const_derives", "with" | "builder" | "defaults")
            | ("default_impl_derives", "builder" | "defaults" | "partial")
            | ("with_or_getter", "with" | "getter" | "partial")
            | ("suffix_derives", "getter" | "partial")
            | ("conv_derives", "with" | "builder" | "defaults" | "setters")
            | ("getter_view_derives", "getter" | "builder")
    )
}
