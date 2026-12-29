package schemas

import "list"

// Non-generic leaf type groups for smart setters and getters.
#LeavesSchema: {
	// Boolean types.
	bool!: [...(string & !="")] & list.MinItems(1)
	// Built-in `Copy` types returned by value from `Getter`.
	copy!: [...(string & !="")] & list.MinItems(1)
	// Owned string types that take `impl Into<T>` and return `&str`.
	owned_string!: [...(string & !="")] & list.MinItems(1)
	// Owned path types that take `impl Into<T>` and return `&Path`.
	owned_path!: [...(string & !="")] & list.MinItems(1)
}

// Known generic containers and how elements append.
#ContainersSchema: {
	// Single-item sequence and set types.
	sequence!: [...(string & !="")] & list.MinItems(1)
	// Types extended via `.push(value)`.
	push_seq!: [...(string & !="")] & list.MinItems(1)
	// Types extended via `.push_back(value)`.
	push_back_seq!: [...(string & !="")] & list.MinItems(1)
	// Sets extended via `.insert(value)`.
	insert_seq!: [...(string & !="")] & list.MinItems(1)
	// Maps extended via `.insert(key, value)`.
	map!: [...(string & !="")] & list.MinItems(1)
}

// Reserved names rejected as bare stems or builder fields.
#IdentifiersSchema: {
	// Bare stems blocked without a prefix or suffix (`self`, `Self`, etc.).
	reserved_bare!: [...(string & !="")] & list.MinItems(1)
	// Field names kept for internal typestate builder slots.
	reserved_builder_fields!: [...(string & !="")] & list.MinItems(1)
}

// Default names shared across derives.
#NamingSchema: {
	// Default path to `bok`.
	crate_path!: string & !=""
	// Default prefix for `#[derive(With)]`.
	with_prefix!: string & !=""
	// Prefix for flag and option clear methods (`without_*`).
	clear_prefix!: string & !=""
	// Prefix for `Option` passthrough setters (`maybe_*`).
	maybe_prefix!: string & !=""
	// Default getter prefix inside `#[derive(Builder)]`.
	builder_getter_prefix!: string & !=""
	// Default prefix for `#[derive(Getter)]`.
	getter_prefix!: string
	// Suffix for mutable readers (`*_mut`).
	mut_suffix!: string & !=""
	// Default setter prefix for `#[derive(Builder)]`.
	builder_prefix!: string
	// Suffix for generated builder structs (`*Builder`).
	builder_suffix!: string & !=""
	// Suffix for generated typestate modules (`*_builder`).
	state_mod_suffix!: string & !=""
	// Name of the synthetic generic parameter for builder typestate.
	state_param!: string & !=""
	// Prefix for internal storage fields on generated builder structs.
	field_storage_prefix!: string & !=""
	// Prefix for internal bridge methods on `#[bok::builder]` impl blocks.
	call_fn_prefix!: string & !=""
	// Default entrypoint name for builders (`builder`).
	start_fn!: string & !=""
	// Default finalizer name for struct builders (`build`).
	finish_fn!: string & !=""
	// Default finalizer name for function builders (`call`).
	fn_finish_fn!: string & !=""
	// Default name for `to_builder`.
	to_builder_fn!: string & !=""
	// Default `const` name for single-preset `#[derive(Defaults)]`.
	defaults_const!: string & !=""
	// Default fn name for single-preset `#[derive(Defaults)]`.
	defaults_fn!: string & !=""
	// Default prefix for `#[derive(Partial)]` structs.
	partial_prefix!: string & !=""
}

// One `rename_all` case entry.
#CaseStyleEntry: {
	// Rust `CaseRule` variant name.
	variant!: string & !=""
	// String value accepted by `rename_all = "..."`.
	name!: #CaseStyleChoice
}

// Extensions and format names for `Defaults`.
#FormatsSchema: {
	// Extensions and names for TOML.
	toml!: [...(string & !="")] & list.MinItems(1)
	// Extensions and names for YAML (and JSON).
	yaml!: [...(string & !="")] & list.MinItems(1)
}

// One duration unit rule for `core::time::Duration`.
#DurationEntry: {
	// Unit text (`ns`, `us`, `ms`, `s`, `m`, `h`).
	suffix!: string & !=""
	// `Duration` constructor (`from_secs`, `from_millis`, etc.).
	ctor!: string & !=""
	// Scale factor passed to `ctor`.
	scale!: int & >0
}

// Root schema for `codegen/schema/defaults.toml`.
#DefaultsSchema: {
	// Non-generic leaf types for smart setters and getters.
	leaves!: #LeavesSchema
	// Known std and common collection types.
	containers!: #ContainersSchema
	// Reserved bare method names and internal builder field names.
	identifiers!: #IdentifiersSchema
	// Default prefixes, suffixes, and names across derives.
	naming!: #NamingSchema
	// Case styles for `EnumStr` `rename_all`.
	case_styles!: [...#CaseStyleEntry] & list.MinItems(1)
	// File extensions and format aliases for `Defaults`.
	formats!: #FormatsSchema
	// Duration units parsed by `Defaults`.
	durations!: [...#DurationEntry] & list.MinItems(1)
}

// Referential strict schema for `codegen/schema/defaults.toml`.
#DefaultsSchemaStrict: #DefaultsSchema & {
	leaves:                  _
	containers:              _
	case_styles:             _
	_allLeaves:              list.Concat([leaves.bool, leaves.copy, leaves.owned_string, leaves.owned_path])
	_uniqueLeaves:           list.UniqueItems() & _allLeaves
	_allContainers:          list.Concat([containers.sequence, containers.map])
	_uniqueContainers:       list.UniqueItems() & _allContainers
	_allAppendContainers:    list.Concat([containers.push_seq, containers.push_back_seq, containers.insert_seq, containers.map])
	_uniqueAppendContainers: list.UniqueItems() & _allAppendContainers
	_caseNames:              [for s in case_styles {s.name}]
	_uniqueCases:            list.UniqueItems() & _caseNames
}
