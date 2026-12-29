package schemas

import (
	"list"
	"struct"
)

// Shape of one shared keyword atom.
#AtomShape: "wrapper" | "enum"

// Target Rust module under `crates/macros/src/syntax/attr/generated/`.
#GrammarModule:
	"struct_grammar" |
		"field_grammar" |
		"enum_grammar" |
		"sub_grammars"

// One keyword arm in an `#AtomSchema`.
#AtomVariantSchema: {
	// Keyword matched on the token stream.
	keyword!: string & !=""
	// Variant name when `shape = "enum"`.
	variant?: string & !=""
	// Payload type when `shape = "enum"`.
	payload?: string & !=""
	// Parse code run after the keyword (`shape = "enum"`).
	parse?: string & !=""
	// Value code run after the keyword (`shape = "wrapper"`).
	expr?: string & !=""
	// Whether `parse` returns `(value, span)`.
	returns_span?: bool
}

// Shared atom parsed from one or more keywords.
#AtomSchema: {
	// Rust type name for this atom.
	name!: string & !=""
	// Doc comment for this Rust item.
	doc!: string & !=""
	// Feature alias from `[cfgs]`.
	cfg!: string & !=""
	// Whether this atom is a wrapper struct or an enum.
	shape!: #AtomShape
	// Inner payload type when `shape = "wrapper"`.
	inner_ty?: string & !=""
	// Whether this atom derives `Copy`.
	copy?: bool
	// Keywords parsed by this atom.
	variants!: [...#AtomVariantSchema] & list.MinItems(1)
}

// Scoped derive block like `getter(...)` or bare `#[bok(getter)]`.
#ScopeEntrySchema: {
	// Scope keyword (`with`, `getter`, `builder`, `defaults`, `partial`).
	keyword!: string & !=""
	// Variant name on the outer enum.
	variant!: string & !=""
	// Inner enum parsed inside `(...)`.
	inner!: string & !=""
	// Feature alias that owns this scope.
	owner!: string & !=""
	// Allow bare `#[bok(<scope>)]` without parens for field opt-in.
	allow_bare?: bool
}

// Reference to an `#AtomSchema` inside a grammar.
#AtomRefSchema: {
	// Variant name on the outer enum.
	variant!: string & !=""
	// Atom name in `[[atoms]]`.
	atom!: string & !=""
}

// Local keyword arm not backed by a shared atom.
#ExtraEntrySchema: {
	// Keyword matched on the token stream.
	keyword!: string & !=""
	// Variant name on the outer enum.
	variant!: string & !=""
	// Optional Rust payload type for the variant.
	payload?: string & !=""
	// Optional parse code run after the keyword.
	parse?: string & !=""
	// Omit the trailing `Span` field on this variant.
	no_span?: bool
	// Whether `parse` returns `(value, span)`.
	returns_span?: bool
	// Box the payload in this variant.
	boxed?: bool
	// Optional narrower feature alias for this arm.
	owner?: string & !=""
}

// Rule that rejects unscoped top-level keywords with a help hint.
#UnscopedOptionSchema: {
	// Unscoped keywords rejected at top level.
	keywords!: [...(string & !="")] & list.MinItems(1)
	// Scoped hint shown in the compiler error.
	help!: string & !=""
}

// One `#[bok(...)]` grammar enum.
#GrammarDefSchema: {
	// Rust enum name.
	name!: string & !=""
	// Doc comment for this enum.
	doc!: string & !=""
	// Target module for this grammar.
	module!: #GrammarModule
	// Feature alias from `[cfgs]` that gates this grammar.
	cfg!: string & !=""
	// Narrower owner feature alias; emits a stub when off.
	owner?: string & !=""
	// Target label shown in unknown-option errors.
	target!: string & !=""
	// Scoped sub-grammars like `with(...)` or `getter(...)`.
	scopes?: [...#ScopeEntrySchema]
	// Shared atoms used in this grammar.
	atoms?: [...#AtomRefSchema]
	// Local keywords not backed by an atom.
	extras?: [...#ExtraEntrySchema]
	// Outer scopes rejected inside this scope.
	reject_nested_scopes?: [...(string & !="")]
	// Reject bare `prefix`/`no_prefix` in builder scopes.
	reject_ambiguous_builder_affix?: bool
	// Struct-only keywords rejected on `#[bok::builder]` functions.
	reject_struct_only?: [...(string & !="")]
	// Keywords rejected at top level with a help hint.
	reject_unscoped?: [...#UnscopedOptionSchema]
}

// Root schema for `codegen/schema/grammar.toml`.
#GrammarSchema: {
	// Named Cargo `cfg(...)` aliases shared by atoms and grammars.
	cfgs!: {
		[string & !=""]: string & !=""
	} & struct.MinFields(1)
	// Shared keyword atoms used across grammars.
	atoms!: [...#AtomSchema] & list.MinItems(1)
	// Grammar enums that implement `syn::parse::Parse`.
	grammars!: [...#GrammarDefSchema] & list.MinItems(1)
}

// Referential strict schema for `codegen/schema/grammar.toml`.
#GrammarSchemaStrict: #GrammarSchema & {
	cfgs:       _
	atoms:      _
	_cfgNames:  {for k, _ in cfgs {(k): true}}
	_atomNames: {for a in atoms {(a.name): true}}
	atoms: [...{
		cfg:       _
		_validCfg: _cfgNames[cfg] & true
	}]
	grammars: [...{
		cfg:       _
		owner?:    _
		scopes?:   _
		atoms?:    _
		extras?:   _
		_validCfg: _cfgNames[cfg] & true
		if owner != _|_ {
			_validOwner: _cfgNames[owner] & true
		}
		if scopes != _|_ {
			scopes: [...{
				owner:            _
				_validScopeOwner: _cfgNames[owner] & true
			}]
		}
		if atoms != _|_ {
			atoms: [...{
				atom:       _
				_validAtom: _atomNames[atom] & true
			}]
		}
		if extras != _|_ {
			extras: [...{
				owner?: _
				if owner != _|_ {
					_validExtraOwner: _cfgNames[owner] & true
				}
			}]
		}
	}]
}
