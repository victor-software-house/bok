//! Stores once-set spanned slots for struct and enum flags.

#[cfg(feature = "builder")]
use proc_macro2::Span;
#[cfg(feature = "builder")]
use syn::{Ident, Path as RustPath};
use syn::{Result, Visibility};

#[cfg(any(feature = "with", feature = "getter"))]
use super::super::generated::atoms::AffixAtom;
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::super::generated::atoms::ConstAtom;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use super::super::generated::atoms::DefaultImplAtom;
#[cfg(feature = "with")]
use super::super::generated::atoms::NestedAtom;
#[cfg(any(feature = "with", feature = "builder"))]
use super::super::generated::atoms::{BoolAtom, InputConvAtom};
#[cfg(feature = "builder")]
use super::super::generated::atoms::{
    BuilderAffixAtom, BuilderGetterAtom, BuilderNaming, OverwriteAtom, ToBuilderAtom,
};
use super::super::generated::atoms::{CommonAtom, FieldSelectionAtom};
#[cfg(feature = "getter")]
use super::super::generated::atoms::{GetterViewAtom, MutAtom, SuffixAtom};
use super::super::parse::AttrSlot;
#[cfg(feature = "with")]
use super::super::policies::NestedDefault;
use super::super::policies::PrefixPolicy;
#[cfg(any(feature = "with", feature = "builder"))]
use super::super::policies::{BoolPolicy, ConstMode, IntoPolicy};
#[cfg(feature = "builder")]
use super::super::policies::{
    BuilderDerives, BuilderGetterDefault, DefaultImplMode, IntoFutureMode, OverwritePolicy,
    ToBuilderMode,
};
#[cfg(feature = "getter")]
use super::super::policies::{GetterReturn, MutPolicy};
use super::super::selection::FieldSelection;
use super::StructOptions;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::type_pattern::OnRule;

#[derive(Default)]
pub(super) struct ContainerSlots {
    vis: AttrSlot<Visibility>,
    selection: AttrSlot<FieldSelection>,
    #[cfg(feature = "builder")]
    crate_path: AttrSlot<RustPath>,
    #[cfg(any(feature = "with", feature = "builder"))]
    into: AttrSlot<IntoPolicy>,
    #[cfg(any(feature = "with", feature = "builder"))]
    bool_policy: AttrSlot<BoolPolicy>,
    #[cfg(any(feature = "with", feature = "builder"))]
    const_mode: AttrSlot<ConstMode>,
    #[cfg(feature = "builder")]
    builder_derives: BuilderDerives,
    #[cfg(any(feature = "with", feature = "builder"))]
    on_rules: Vec<OnRule>,
    #[cfg(feature = "with")]
    nested: AttrSlot<NestedDefault>,
    #[cfg(feature = "getter")]
    getter_return: AttrSlot<GetterReturn>,
    #[cfg(feature = "getter")]
    mut_policy: AttrSlot<MutPolicy>,
    #[cfg(feature = "getter")]
    suffix: AttrSlot<PrefixPolicy>,
    prefix: AttrSlot<PrefixPolicy>,
    #[cfg(feature = "builder")]
    builder_getter_prefix: AttrSlot<PrefixPolicy>,
    #[cfg(feature = "builder")]
    builder_name: AttrSlot<Ident>,
    #[cfg(feature = "builder")]
    state_mod: AttrSlot<Ident>,
    #[cfg(feature = "builder")]
    start_fn: AttrSlot<Ident>,
    #[cfg(feature = "builder")]
    finish_fn: AttrSlot<Ident>,
    #[cfg(feature = "builder")]
    to_builder: AttrSlot<(ToBuilderMode, Option<Ident>)>,
    #[cfg(feature = "builder")]
    overwrite: AttrSlot<OverwritePolicy>,
    #[cfg(feature = "builder")]
    builder_getter: AttrSlot<BuilderGetterDefault>,
    #[cfg(feature = "builder")]
    default_impl: AttrSlot<DefaultImplMode>,
    #[cfg(feature = "builder")]
    into_future: AttrSlot<IntoFutureMode>,
}

impl ContainerSlots {
    pub(super) fn apply_selection(
        &mut self,
        FieldSelectionAtom(selection, span): FieldSelectionAtom,
    ) -> Result<()> {
        self.selection.set(selection, span, "only/except")
    }

    pub(super) fn apply_common(&mut self, atom: CommonAtom) -> Result<()> {
        match atom {
            CommonAtom::Vis(vis, span) => self.vis.set(vis, span, "vis"),
            CommonAtom::Crate(path, span) => {
                #[cfg(feature = "builder")]
                return self.crate_path.set(path, span, "crate");
                #[cfg(not(feature = "builder"))]
                {
                    let _ = (path, span);
                    Ok(())
                }
            }
        }
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(super) fn apply_input(&mut self, InputConvAtom(policy, span): InputConvAtom) -> Result<()> {
        self.into.set(policy, span, "into/exact")
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(super) fn apply_bool(&mut self, BoolAtom(policy, span): BoolAtom) -> Result<()> {
        self.bool_policy.set(policy, span, "flag/bool_param")
    }

    #[cfg(any(
        feature = "with",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(super) fn apply_const(&mut self, ConstAtom(mode, span): ConstAtom) -> Result<()> {
        #[cfg(any(feature = "with", feature = "builder"))]
        return self.const_mode.set(mode, span, "const/no_const");
        #[cfg(not(any(feature = "with", feature = "builder")))]
        {
            let _ = (mode, span);
            Ok(())
        }
    }

    #[cfg(any(
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    pub(super) fn apply_default_impl(
        &mut self,
        DefaultImplAtom(mode, span): DefaultImplAtom,
    ) -> Result<()> {
        #[cfg(feature = "builder")]
        return self.default_impl.set(mode, span, "default/no_default");
        #[cfg(not(feature = "builder"))]
        {
            let _ = (mode, span);
            Ok(())
        }
    }

    #[cfg(feature = "getter")]
    pub(super) fn apply_view(&mut self, GetterViewAtom(mode, span): GetterViewAtom) -> Result<()> {
        self.getter_return.set(mode, span, "copy/ref/deref")
    }

    #[cfg(feature = "getter")]
    pub(super) fn apply_mut(&mut self, MutAtom(policy, span): MutAtom) -> Result<()> {
        self.mut_policy.set(policy, span, "mut/no_mut")
    }

    #[cfg(feature = "with")]
    pub(super) fn apply_nested(&mut self, NestedAtom(policy, span): NestedAtom) -> Result<()> {
        self.nested.set(policy, span, "nested/no_nested")
    }

    #[cfg(any(feature = "with", feature = "getter"))]
    pub(super) fn apply_affix(&mut self, AffixAtom(policy, span): AffixAtom) -> Result<()> {
        self.prefix.set(policy, span, "prefix/no_prefix")
    }

    #[cfg(feature = "getter")]
    pub(super) fn apply_suffix(&mut self, SuffixAtom(policy, span): SuffixAtom) -> Result<()> {
        self.suffix.set(policy, span, "suffix/no_suffix")
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_builder_affix(&mut self, atom: BuilderAffixAtom) -> Result<()> {
        match atom {
            BuilderAffixAtom::Setter(policy, span) => {
                self.prefix
                    .set(policy, span, "setter_prefix/no_setter_prefix")
            }
            BuilderAffixAtom::Getter(policy, span) => {
                self.builder_getter_prefix
                    .set(policy, span, "getter_prefix/no_getter_prefix")
            }
        }
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_naming(&mut self, naming: BuilderNaming) -> Result<()> {
        match naming {
            BuilderNaming::BuilderName(ident, span) => {
                self.builder_name.set(ident, span, "builder_name")
            }
            BuilderNaming::StateMod(ident, span) => self.state_mod.set(ident, span, "state_mod"),
            BuilderNaming::StartFn(ident, span) => self.start_fn.set(ident, span, "start_fn"),
            BuilderNaming::FinishFn(ident, span) => self.finish_fn.set(ident, span, "finish_fn"),
        }
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_to_builder(&mut self, atom: ToBuilderAtom) -> Result<()> {
        const GROUP: &str = "to_builder/to_builder_fn/no_to_builder";
        match atom {
            ToBuilderAtom::Emit(span) => {
                self.to_builder
                    .set((ToBuilderMode::Emit, None), span, GROUP)
            }
            ToBuilderAtom::CustomName(ident, span) => {
                self.to_builder
                    .set((ToBuilderMode::Emit, Some(ident)), span, GROUP)
            }
            ToBuilderAtom::Omit(span) => {
                self.to_builder
                    .set((ToBuilderMode::Omit, None), span, GROUP)
            }
        }
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_overwrite(
        &mut self,
        OverwriteAtom(policy, span): OverwriteAtom,
    ) -> Result<()> {
        self.overwrite
            .set(policy, span, "overwritable/no_overwritable")
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_builder_getter(
        &mut self,
        BuilderGetterAtom(mode, span): BuilderGetterAtom,
    ) -> Result<()> {
        self.builder_getter.set(mode, span, "getter/no_getter")
    }

    #[cfg(feature = "builder")]
    pub(super) fn apply_into_future(&mut self, mode: IntoFutureMode, span: Span) -> Result<()> {
        self.into_future.set(mode, span, "into_future")
    }

    #[cfg(feature = "builder")]
    pub(super) fn merge_derives(&mut self, derives: BuilderDerives) {
        self.builder_derives.merge(derives);
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(super) fn push_on_rule(&mut self, rule: OnRule) {
        self.on_rules.push(rule);
    }

    pub(super) fn commit_into(self, options: &mut StructOptions) {
        if let Some(vis) = self.vis.get() {
            options.vis = Some(vis.clone());
        }
        if let Some(selection) = self.selection.get() {
            options.selection = selection.clone();
        }
        if let Some(prefix) = self.prefix.get() {
            options.prefix = prefix.clone();
        }
        #[cfg(any(feature = "with", feature = "builder"))]
        {
            options.into = self.into.unwrap_or(options.into);
            options.bool_policy = self.bool_policy.unwrap_or(options.bool_policy);
            options.const_mode = self.const_mode.unwrap_or(options.const_mode);
        }
        #[cfg(feature = "with")]
        {
            options.nested_default = self.nested.unwrap_or(options.nested_default);
        }
        #[cfg(feature = "getter")]
        {
            options.getter_return = self.getter_return.unwrap_or(options.getter_return);
            options.mut_policy = self.mut_policy.unwrap_or(options.mut_policy);
            if let Some(suffix) = self.suffix.get() {
                options.suffix = suffix.clone();
            }
        }
        #[cfg(feature = "builder")]
        self.commit_builder_into(options);
        #[cfg(any(feature = "with", feature = "builder"))]
        options.on_rules.extend(self.on_rules);
    }

    #[cfg(feature = "builder")]
    fn commit_builder_into(&self, options: &mut StructOptions) {
        if let Some(path) = self.crate_path.get() {
            options.crate_path = Some(path.clone());
        }
        if let Some(prefix) = self.builder_getter_prefix.get() {
            options.builder_getter_prefix = prefix.clone();
        }
        if let Some(ident) = self.builder_name.get() {
            options.builder_name = Some(ident.clone());
        }
        if let Some(ident) = self.state_mod.get() {
            options.state_mod = Some(ident.clone());
        }
        if let Some(ident) = self.start_fn.get() {
            options.start_fn = Some(ident.clone());
        }
        if let Some(ident) = self.finish_fn.get() {
            options.finish_fn = Some(ident.clone());
        }
        if let Some((mode, name)) = self.to_builder.get() {
            options.to_builder_mode = *mode;
            options.to_builder_fn.clone_from(name);
        }
        options.overwrite = self.overwrite.unwrap_or(options.overwrite);
        options.builder_getter = self.builder_getter.unwrap_or(options.builder_getter);
        options.default_impl = self.default_impl.unwrap_or(options.default_impl);
        options.builder_derives.merge(self.builder_derives);
        if let Some(mode) = self.into_future.copied() {
            options.into_future = Some(mode);
        }
    }
}
