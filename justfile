clippy_scope := "--workspace --all-targets --all-features --locked"

# List all available recipes (default when running `just` with no arguments).
default:
    @just --list

fmt:
    cargo +nightly fmt --all

lint: lint-clippy lint-fmt lint-deps

lint-clippy:
    cargo +stable clippy {{clippy_scope}} -- -D warnings

lint-fmt:
    cargo +nightly fmt --all --check

lint-deps:
    cargo +stable shear

fix:
    cargo +stable clippy --fix {{clippy_scope}} --allow-dirty
    just fmt
    just lint

dev:
    cargo tauri dev

test:
    cargo +stable test --workspace --all-features --locked

doc:
    RUSTDOCFLAGS="${RUSTDOCFLAGS:-} -D warnings" cargo +stable doc --workspace --all-features --no-deps --locked

audit:
    cargo +stable deny check advisories bans licenses sources

check: lint test doc audit

[positional-arguments]
check-msrv package:
    #!/usr/bin/env bash
    set -euo pipefail
    metadata=$(cargo +stable metadata --no-deps --format-version 1 --locked)
    msrv=$(jq -er --arg name "$1" '
        .workspace_members as $members
        | .packages[]
        | select(.id as $id | $members | index($id))
        | select(.name == $name)
        | .rust_version // error("selected package must declare rust-version")
    ' <<< "$metadata")
    rustup toolchain install "$msrv" --profile minimal
    cargo +"$msrv" check --package "$1" --all-targets --all-features --locked

bundle:
    cargo tauri build

build: bundle

lint-web:
    cd frontend && vp check

fix-web:
    cd frontend && vp check --fix

test-web:
    cd frontend && vp test run

icon:
    cd storekeeper-app-tauri && cargo tauri icon icons/app-icon.svg

upgrade-deps:
    cargo update
    cd frontend && vp update

# `vp migrate` re-pins vite-plus, the vite alias, and the bundled vitest to the
# CLI's release. Updating those packages by hand desynchronises the set.
upgrade-vp:
    vp upgrade
    cd frontend && vp migrate

