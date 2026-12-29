//! Tests for the `#[bok(...)]` macro grammar.

use indoc::indoc;
use insta::assert_snapshot;
use rstest::{Context, rstest};
use syn::{
    Token,
    parse::{Parse, Parser},
    parse_str,
    punctuated::Punctuated,
};

use super::generated::{
    field_grammar::{
        BuilderFieldAttr, DefaultsFieldAttr, FieldAttr, GetterFieldAttr, PartialFieldAttr,
        WithFieldAttr,
    },
    struct_grammar::{
        BuilderStructAttr, DefaultsPresetAttr, DefaultsStructAttr, FnBuilderAttr, GetterStructAttr,
        PartialStructAttr, StructAttr, WithStructAttr,
    },
    sub_grammars::{
        DeriveTrait, EachClause, GetterFieldClause, InlineClause, IntoFutureClause, OnClause,
    },
};
use crate::snapshot_case_settings;

fn parse_list<T: Parse>(input: &str) -> Result<Vec<T>, String> {
    let parsed: Punctuated<T, Token![,]> =
        Parser::parse_str(Punctuated::parse_terminated, input).map_err(|err| err.to_string())?;
    Ok(parsed.into_iter().collect())
}

#[rstest]
#[case::struct_all_scopes(indoc! {r#"
    with(prefix = "set_", no_prefix, nested, no_nested, const, no_const, into, exact, bool_param, flag, only, only(a, b), except(c)),
    getter(prefix = "get_", no_prefix, suffix = "_v", no_suffix, copy, ref, deref, mut, no_mut, only, only(a), except(b)),
    builder(
        setter_prefix = "set_", no_setter_prefix, getter_prefix = "get_", no_getter_prefix,
        overwritable, no_overwritable, getter, no_getter, const, no_const,
        default, no_default, into, exact, bool_param, flag,
        builder_name = "B", state_mod = "s", start_fn = "new", finish_fn = "done",
        to_builder, to_builder_fn = "tb", no_to_builder, derive(Clone), on(String, into),
        only, only(a), except(b)
    ),
    defaults(
        file = "a.toml", format = "toml", section = "s", const, no_const, default, no_default,
        allow_unknown, deny_unknown, only, only(a), except(b),
        preset(file = "b.toml", section = "ascii", fn_name = "ascii", const_name = "ASCII", default, const, vis = pub(crate))
    ),
    partial(name = "P", prefix = "Partial", no_prefix, suffix = "Patch", no_suffix, wrap_option, flatten_option, default, no_default, only, only(a), except(b)),
    vis = pub(crate), crate = ::bok
"#})]
fn parses_valid_struct_grammar_clauses(#[case] raw: &str) {
    let items = parse_list::<StructAttr>(raw).expect("valid StructAttr list");
    assert_eq!(items.len(), 7);
}

#[rstest]
#[case::field_all_scopes(indoc! {r#"
    with,
    getter,
    builder,
    defaults,
    partial,
    with(prefix = "set_", no_prefix, nested, no_nested, const, no_const, into, exact, bool_param, flag, each = "add", each(name = "push_into", into), each(name = "push_exact", exact), iter, skip, rename = "a", vis = pub, try_into, from_str, clone, map = |v: u8| v),
    getter(prefix = "get_", no_prefix, suffix = "_v", no_suffix, copy, ref, deref, mut, no_mut, skip, rename = "b", vis = pub),
    builder(
        setter_prefix = "set_", no_setter_prefix,
        overwritable, no_overwritable, getter, no_getter, getter(name = "g"), getter(prefix = "p_", copy), getter(no_prefix, ref), getter(deref),
        start_fn, required, field, default, default = 1, into, exact, bool_param, flag, each = "push", each(name = "add_into", into), iter, skip, rename = "c", vis = pub, try_into, from_str, clone, map = |v: u8| v
    ),
    defaults(key = "k", default = 1, inline, inline(default), skip, map = |v: u8| v),
    partial(skip, vis = pub(crate), nested, wrap_option, flatten_option)
"#})]
fn parses_valid_field_grammar_clauses(#[case] raw: &str) {
    let items = parse_list::<FieldAttr>(raw).expect("valid FieldAttr list");
    assert_eq!(items.len(), 10);
}

#[rstest]
#[case::fn_builder_all(indoc! {r#"
    setter_prefix = "set_", no_setter_prefix, getter_prefix = "get_", no_getter_prefix,
    overwritable, no_overwritable, getter, no_getter, const, no_const, into, exact,
    bool_param, flag, builder_name = "B", state_mod = "s", start_fn = "new", finish_fn = "call",
    derive(Debug), on(String, into), into_future, into_future(local), vis = pub, crate = ::bok
"#})]
fn parses_valid_fn_builder_clauses(#[case] raw: &str) {
    let items = parse_list::<FnBuilderAttr>(raw).expect("valid FnBuilderAttr list");
    assert_eq!(items.len(), 24);
}

#[rstest]
#[case::on(
    "on",
    "into, exact, required, overwritable, no_overwritable, default, try_into, from_str, clone",
    9
)]
#[case::getter(
    "getter",
    r#"name = "g", prefix = "p_", no_prefix, copy, ref, deref"#,
    6
)]
#[case::derive("derive", "Clone, Debug, PartialEq, Eq", 4)]
#[case::into_future_local("into_future", "local", 1)]
#[case::into_future_send("into_future", "send", 1)]
#[case::inline_default("inline", "default", 1)]
#[case::each("each", r#"name = "add_item", into, exact"#, 3)]
#[case::preset(
    "preset",
    r#"file = "a.toml", format = "toml", section = "ascii", fn_name = "ascii", const_name = "ASCII", const, no_const, default, no_default, allow_unknown, deny_unknown, vis = pub(crate)"#,
    12
)]
fn parses_all_sub_grammar_clauses(
    #[case] target: &str,
    #[case] raw: &str,
    #[case] expected_len: usize,
) {
    let count = match target {
        "on" => parse_list::<OnClause>(raw).expect("valid OnClause").len(),
        "getter" => parse_list::<GetterFieldClause>(raw)
            .expect("valid GetterFieldClause")
            .len(),
        "derive" => parse_list::<DeriveTrait>(raw).expect("valid derives").len(),
        "into_future" => usize::from(parse_str::<IntoFutureClause>(raw).is_ok()),
        "inline" => usize::from(parse_str::<InlineClause>(raw).is_ok()),
        "each" => parse_list::<EachClause>(raw)
            .expect("valid EachClause")
            .len(),
        "preset" => parse_list::<DefaultsPresetAttr>(raw)
            .expect("valid DefaultsPresetAttr")
            .len(),
        other => panic!("unexpected target {other}"),
    };
    assert_eq!(count, expected_len);
}

#[rstest]
#[case::struct_unknown("bogus")]
#[case::struct_unscoped_suffix(r#"suffix = "_v""#)]
#[case::struct_unscoped_no_suffix("no_suffix")]
#[case::struct_unscoped_getter_prefix(r#"getter_prefix = "get_""#)]
#[case::struct_unscoped_no_getter_prefix("no_getter_prefix")]
#[case::struct_unscoped_only("only(a)")]
#[case::struct_unscoped_except("except(a)")]
#[case::struct_unscoped_no_getter("no_getter")]
#[case::struct_unscoped_preset(r#"preset(section = "ascii")"#)]
#[case::struct_nested_in_with("with(getter(mut))")]
#[case::struct_nested_in_getter("getter(with(nested))")]
#[case::struct_nested_in_builder("builder(defaults(const))")]
#[case::struct_nested_in_defaults("defaults(builder(getter))")]
fn rejects_invalid_struct_grammar(#[context] ctx: Context, #[case] raw: &str) {
    let err = parse_list::<StructAttr>(raw).err().expect("expected error");
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::field_unknown("bogus")]
#[case::field_unscoped_suffix(r#"suffix = "_v""#)]
#[case::field_unscoped_no_setter_prefix("no_setter_prefix")]
#[case::field_unscoped_skip("skip")]
#[case::field_unscoped_rename(r#"rename = "x""#)]
#[case::field_unscoped_vis("vis = pub")]
#[case::field_unscoped_no_getter("no_getter")]
#[case::field_unscoped_only("only(a)")]
#[case::field_unscoped_except("except(a)")]
#[case::field_struct_only_builder_name(r#"builder_name = "B""#)]
#[case::field_struct_only_file(r#"file = "a.toml""#)]
#[case::field_nested_in_with("with(builder(required))")]
#[case::field_nested_in_getter("getter(defaults(inline))")]
#[case::field_nested_in_builder("builder(with(nested))")]
#[case::field_nested_in_defaults("defaults(getter(copy))")]
#[case::field_each_missing_name("each(into)")]
#[case::field_each_bare("each")]
fn rejects_invalid_field_grammar(#[context] ctx: Context, #[case] raw: &str) {
    let err = parse_list::<FieldAttr>(raw).err().expect("expected error");
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::with_struct_unknown("with_struct", "bogus")]
#[case::getter_struct_unknown("getter_struct", "bogus")]
#[case::builder_struct_unknown("builder_struct", "bogus")]
#[case::builder_struct_bare_prefix("builder_struct", r#"prefix = "set_""#)]
#[case::builder_struct_bare_no_prefix("builder_struct", "no_prefix")]
#[case::defaults_struct_unknown("defaults_struct", "bogus")]
#[case::partial_struct_unknown("partial_struct", "bogus")]
#[case::with_field_unknown("with_field", "bogus")]
#[case::getter_field_unknown("getter_field", "bogus")]
#[case::builder_field_unknown("builder_field", "bogus")]
#[case::builder_field_bare_prefix("builder_field", r#"prefix = "set_""#)]
#[case::defaults_field_unknown("defaults_field", "bogus")]
#[case::partial_field_unknown("partial_field", "bogus")]
#[case::fn_builder_unknown("fn_builder", "bogus")]
#[case::fn_builder_bare_prefix("fn_builder", r#"prefix = "set_""#)]
#[case::on_clause_unknown("on", "bogus")]
#[case::getter_cfg_unknown("getter", "bogus")]
#[case::derive_trait_unknown("derive", "Copy")]
#[case::into_future_unknown("into_future", "bogus")]
#[case::inline_clause_unknown("inline", "strict")]
#[case::each_clause_unknown("each", "bogus")]
#[case::preset_clause_unknown("preset", "bogus")]
fn rejects_invalid_sub_grammars(#[context] ctx: Context, #[case] target: &str, #[case] raw: &str) {
    let err = match target {
        "with_struct" => parse_str::<WithStructAttr>(raw).err().expect("error"),
        "getter_struct" => parse_str::<GetterStructAttr>(raw).err().expect("error"),
        "builder_struct" => parse_str::<BuilderStructAttr>(raw).err().expect("error"),
        "defaults_struct" => parse_str::<DefaultsStructAttr>(raw).err().expect("error"),
        "partial_struct" => parse_str::<PartialStructAttr>(raw).err().expect("error"),
        "with_field" => parse_str::<WithFieldAttr>(raw).err().expect("error"),
        "getter_field" => parse_str::<GetterFieldAttr>(raw).err().expect("error"),
        "builder_field" => parse_str::<BuilderFieldAttr>(raw).err().expect("error"),
        "defaults_field" => parse_str::<DefaultsFieldAttr>(raw).err().expect("error"),
        "partial_field" => parse_str::<PartialFieldAttr>(raw).err().expect("error"),
        "fn_builder" => parse_str::<FnBuilderAttr>(raw).err().expect("error"),
        "on" => parse_str::<OnClause>(raw).err().expect("error"),
        "getter" => parse_str::<GetterFieldClause>(raw).err().expect("error"),
        "derive" => parse_str::<DeriveTrait>(raw).err().expect("error"),
        "into_future" => parse_str::<IntoFutureClause>(raw).err().expect("error"),
        "inline" => parse_str::<InlineClause>(raw).err().expect("error"),
        "each" => parse_str::<EachClause>(raw).err().expect("error"),
        "preset" => parse_str::<DefaultsPresetAttr>(raw).err().expect("error"),
        other => panic!("unexpected target {other}"),
    };
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err.to_string()));
}
