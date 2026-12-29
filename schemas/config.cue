package schemas

import "list"

// Parsing strategy for one key or affix pair inside a `[package.metadata.bok.*]` section.
#FieldParser:
	"prefix_pair" |
		"suffix_pair" |
		"enum_str" |
		"toggle" |
		"case_style" |
		"rust_path" |
		"path_array"

// One string-to-variant mapping inside `#EnumParserSchema`.
#EnumChoiceSchema: {
	// TOML string value.
	key!: string & !=""
	// Rust enum variant identifier.
	variant!: string & !=""
}

// Closed string enum decoder definition.
#EnumParserSchema: {
	// Logical enum name referenced by `enum_ref`.
	name!: string & !=""
	// Generated Rust parser function name.
	fn_name!: string & !=""
	// Target Rust policy enum type.
	target!: string & !=""
	// Allowed TOML string keys and their Rust enum variants.
	choices!: [...#EnumChoiceSchema] & list.MinItems(1)
}

// Root-level key inventory for `[package.metadata.bok]` and `bok.toml`.
#RootSchema: {
	// Allowed root-level scalar/array keys (section names are added automatically).
	keys!: [...(string & !="")] & list.MinItems(1)
}

// One key (or affix pair) inside a `#SectionSchema`.
#SectionFieldSchema: {
	// Primary TOML key name.
	key!: string & !=""
	// Companion boolean opt-out key for affix pairs (`no_prefix`, `no_suffix`, etc.).
	no_key?: string & !=""
	// Decoder strategy for this key.
	parser!: #FieldParser
	// Referenced `[[enums]]` name when `parser = "enum_str"`.
	enum_ref?: string & !=""
	// Rust variant path when `parser = "toggle"` is `true`.
	on?: string & !=""
	// Rust variant path when `parser = "toggle"` is `false`.
	off?: string & !=""
	// Target field name on the generated section config struct.
	field!: string & !=""
}

// One per-derive configuration section table.
#SectionSchema: {
	// Section table name (`with`, `builder`, `getter`, `defaults`, `enum_str`, `partial`).
	name!: string & !=""
	// Feature-gate alias from `grammar.toml` `[cfgs]`.
	cfg!: string & !=""
	// Reject bare `prefix`/`no_prefix` with an explicit builder disambiguation diagnostic.
	reject_ambiguous_prefix?: bool
	// Reject combining `serde` with `serialize` or `deserialize` in the same table.
	reject_serde_overlap?: bool
	// Keys allowed inside this section.
	fields!: [...#SectionFieldSchema] & list.MinItems(1)
}

// Root schema for `codegen/schema/config.toml`.
#ConfigSchema: {
	// Closed string enums shared across root and section config keys.
	enums!: [...#EnumParserSchema] & list.MinItems(1)
	// Root-level keys allowed directly under `[package.metadata.bok]` or `bok.toml`.
	root!: #RootSchema
	// Per-derive configuration sections (`[with]`, `[builder]`, `[getter]`, etc.).
	sections!: [...#SectionSchema] & list.MinItems(1)
}

// Referential strict schema for `codegen/schema/config.toml`.
#ConfigSchemaStrict: #ConfigSchema & {
	enums:      _
	_enumNames: {for e in enums {(e.name): true}}
	sections: [...{
		fields: [...{
			parser: _
			if parser == "enum_str" {
				enum_ref!:     string
				_validEnumRef: _enumNames[enum_ref] & true
			}
			if parser == "toggle" {
				on!:  string & !=""
				off!: string & !=""
			}
		}]
	}]
}
