#!/usr/bin/env bash
#MISE description="Export Draft 2020-12 JSON Schemas from SSOT CUE schemas"
#USAGE about "Regenerate generated/schemas/*.schema.json from schemas/*.cue."
set -euo pipefail

mkdir -p generated/schemas
cue def --out jsonschema -e '#BokConfig' ./schemas -o generated/schemas/bok.schema.json -f
cue def --out jsonschema -e '#ConfigSchema' ./schemas -o generated/schemas/config.schema.json -f
cue def --out jsonschema -e '#DefaultsSchema' ./schemas -o generated/schemas/defaults.schema.json -f
cue def --out jsonschema -e '#GrammarSchema' ./schemas -o generated/schemas/grammar.schema.json -f
