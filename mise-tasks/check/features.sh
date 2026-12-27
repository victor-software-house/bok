#!/usr/bin/env bash
#MISE description="Each advertised feature set compiles alone"
#MISE env={CARGO_TARGET_DIR = "target/features"}
# verify depends on check:features.
# This file is a starter: the template writes it once and never rewrites it.
# The repository keeps its own feature sets here.
set -euo pipefail

cargo check --locked --workspace --all-targets --no-default-features

metadata=$(cargo metadata --locked --no-deps --format-version 1)

while IFS=$'\t' read -r pkg feature; do
  cargo check --locked --package "$pkg" --no-default-features --features "$feature"
done < <(
  printf '%s\n' "$metadata" | jq -r '
    .packages[]
    | .name as $pkg
    | (.features | keys[])
    | select(. != "default")
    | [$pkg, .]
    | @tsv
  '
)

cargo check --locked --package bok --no-default-features --features builder,with,getters,enum-str,partial
cargo check --locked --package bok --no-default-features --features builder,with,getters,enum-str,partial,alloc
cargo check --locked --workspace --all-targets --all-features
