#!/usr/bin/env bash
#MISE description="Each advertised feature set compiles alone"
#MISE env={CARGO_TARGET_DIR = "target/features"}
# verify depends on check:features.
# This file is a starter: the template writes it once and never rewrites it.
# The repository keeps its own feature sets here.
set -euo pipefail

cargo check --locked --workspace --all-targets --no-default-features

for feature in builder with getters enum-str defaults defaults-toml defaults-yaml alloc std; do
  cargo check --locked --package bok --no-default-features --features "$feature"
done

for feature in builder with getters enum-str defaults defaults-toml defaults-yaml; do
  cargo check --locked --package bok-macros --no-default-features --features "$feature"
done

cargo check --locked --workspace --all-targets --all-features
