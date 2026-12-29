package schemas

import "list"

// Input conversion policy for `with` and `builder` setters.
#IntoChoice: "smart" | "into" | "exact"

// Boolean field setter policy for `with` and `builder`.
#BoolChoice: "flag" | "param"

// Return view policy for `#[derive(bok::Getter)]`.
#GetterReturnChoice: "smart" | "copy" | "ref" | "deref"

// Case conversion rule for `#[derive(bok::EnumStr)]` `rename_all`.
#CaseStyleChoice:
	"kebab-case" |
		"snake_case" |
		"SCREAMING_SNAKE_CASE" |
		"SCREAMING-KEBAB-CASE" |
		"camelCase" |
		"PascalCase" |
		"lowercase" |
		"UPPERCASE"

// Crate-level defaults for `#[derive(bok::With)]`.
#WithSection: {
	// Custom method prefix (default `"with_"`).
	prefix?: string
	// Omit the method prefix when `true`.
	no_prefix?: bool
	// Default input conversion policy for `With`.
	into?: #IntoChoice
	// Default boolean setter policy for `With`.
	"bool"?: #BoolChoice
	// Emit `const fn` setters by default when `true`.
	const?: bool
	// Default composite fields to closure setters (`FnOnce(T) -> T`) when `true`.
	nested?: bool
}

// Crate-level defaults for `#[derive(bok::Builder)]` and `#[bok::builder]`.
#BuilderSection: {
	// Custom setter prefix (default `""`).
	setter_prefix?: string
	// Omit the setter prefix when `true`.
	no_setter_prefix?: bool
	// Custom builder-side getter prefix (default `"get_"`).
	getter_prefix?: string
	// Omit the builder-side getter prefix when `true`.
	no_getter_prefix?: bool
	// Default input conversion policy for builders.
	into?: #IntoChoice
	// Default boolean setter policy for builders.
	"bool"?: #BoolChoice
	// Emit `const` builders by default when `true`.
	const?: bool
	// Allow repeated field assignment on builders when `true`.
	overwritable?: bool
	// Emit builder-side getters for every field by default when `true`.
	getter?: bool
	// Emit `.to_builder()` on struct builders when `true` (default `true`).
	to_builder?: bool
	// Emit `impl Default` on struct builders when `true`.
	default?: bool
}

// Crate-level defaults for `#[derive(bok::Getter)]`.
#GetterSection: {
	// Custom reader prefix (default `""`).
	prefix?: string
	// Omit the reader prefix when `true`.
	no_prefix?: bool
	// Custom reader suffix (default `""`).
	suffix?: string
	// Omit the reader suffix when `true`.
	no_suffix?: bool
	// Default return view policy (`smart`, `copy`, `ref`, `deref`).
	return?: #GetterReturnChoice
	// Also emit `<field>_mut(&mut self)` readers when `true`.
	mut?: bool
}

// Crate-level defaults for `#[derive(bok::Defaults)]`.
#DefaultsSection: {
	// Emit `const` defaults by default when `true`.
	const?: bool
	// Emit `impl Default` in single-preset mode when `true` (default `true`).
	default?: bool
	// Permit unreferenced keys in TOML/YAML files when `true` (default `false`).
	allow_unknown?: bool
}

// Crate-level defaults for `#[derive(bok::EnumStr)]`.
#EnumStrSection: {
	// Default variant naming convention (`kebab-case`, `snake_case`, etc.).
	rename_all?: #CaseStyleChoice
	// Match variant strings ASCII case-insensitively when `true`.
	case_insensitive?: bool
	// Trim ASCII whitespace before matching when `true`.
	trim?: bool
	// Take `self` by value in `as_str(self)` when `true` (default `true`).
	copy?: bool
	// Emit `Display` when `true` (default `true`).
	display?: bool
	// Emit `FromStr` when `true` (default `true`).
	from_str?: bool
	// Emit both `serde::Serialize` and `serde::Deserialize` when `true` (default `false`).
	serde?: bool
	// Emit `serde::Serialize` when `true` (default `false`).
	serialize?: bool
	// Emit `serde::Deserialize` when `true` (default `false`).
	deserialize?: bool
	// Custom Rust path to the `serde` crate (default `"::serde"`).
	serde_crate?: string & !=""
}

// Crate-level defaults for `#[derive(bok::Partial)]`.
#PartialSection: {
	// Companion struct prefix (default `"Partial"`).
	prefix?: string
	// Omit the companion struct prefix when `true`.
	no_prefix?: bool
	// Companion struct suffix (default `""`).
	suffix?: string
	// Omit the companion struct suffix when `true`.
	no_suffix?: bool
	// Emit `impl Default` on the companion struct when `true` (default `true`).
	default?: bool
	// Wrap `Option<T>` fields as `Option<Option<T>>` when `true`.
	wrap_option?: bool
	// Default trait paths derived on every companion partial struct.
	derives?: [...(string & !="")] & list.MinItems(1)
}

// Crate-level `[package.metadata.bok]`, `[workspace.metadata.bok]`, or
// external `bok.toml` configuration.
#BokConfig: {
	// Relative path to an external `bok.toml` file (valid only inside Cargo metadata).
	config?: string & !=""
	// Default input conversion policy cascaded to `[with]` and `[builder]`.
	into?: #IntoChoice
	// Default boolean setter policy cascaded to `[with]` and `[builder]`.
	"bool"?: #BoolChoice
	// Default `const` emission cascaded to `[with]`, `[builder]`, and `[defaults]`.
	const?: bool
	// Custom Rust path to the `bok` runtime crate (default `"::bok"`).
	crate?: string & !=""
	// Additional `Copy` type identifiers returned by value in `Getter` and `Builder` getters.
	copy_types?: [...(string & !="")]
	// Defaults for `#[derive(bok::With)]`.
	with?: #WithSection
	// Defaults for `#[derive(bok::Builder)]` and `#[bok::builder]`.
	builder?: #BuilderSection
	// Defaults for `#[derive(bok::Getter)]`.
	getter?: #GetterSection
	// Defaults for `#[derive(bok::Defaults)]`.
	defaults?: #DefaultsSection
	// Defaults for `#[derive(bok::EnumStr)]`.
	enum_str?: #EnumStrSection
	// Defaults for `#[derive(bok::Partial)]`.
	partial?: #PartialSection
}
