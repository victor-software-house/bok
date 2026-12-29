#!/usr/bin/env bash
#MISE description="Verify CUE schemas, @embed validation, schema bindings, and generated JSON Schemas"
#MISE tags=["check"]
#USAGE about "Check CUE formatting, strict data validation, schema bindings, and generated JSON Schemas."
set -euo pipefail

cue fmt --check ./schemas/... ./codegen/schema/...
cue vet -c ./schemas/... ./codegen/schema/...

check_binding() {
  local file=$1
  local schema=$2
  if grep -qE '^#:schema ' "$file"; then
    printf '%s: bind TOML schema in tombi.toml instead of inline #:schema header\n' "$file" >&2
    exit 1
  fi
  if ! grep -Fq "path = \"${schema}\"" tombi.toml || ! grep -Fq "include = [\"${file}\"]" tombi.toml; then
    printf 'tombi.toml: missing schema binding for %s -> %s\n' "$file" "$schema" >&2
    exit 1
  fi
}

check_binding "codegen/schema/config.toml" "generated/schemas/config.schema.json"
check_binding "codegen/schema/defaults.toml" "generated/schemas/defaults.schema.json"
check_binding "codegen/schema/grammar.toml" "generated/schemas/grammar.schema.json"

tmp_dir=$(mktemp -d)
trap 'rm -rf "$tmp_dir"' EXIT

check_export() {
  local expr=$1
  local out=$2
  local rendered
  rendered="${tmp_dir}/$(basename "$out")"
  cue def --out jsonschema -e "$expr" ./schemas -o "$rendered" -f
  if ! diff -u "$out" "$rendered"; then
    printf "%s is out of date; run 'mise run schemas:generate'\n" "$out" >&2
    exit 1
  fi
}

check_export '#BokConfig' 'generated/schemas/bok.schema.json'
check_export '#ConfigSchema' 'generated/schemas/config.schema.json'
check_export '#DefaultsSchema' 'generated/schemas/defaults.schema.json'
check_export '#GrammarSchema' 'generated/schemas/grammar.schema.json'
