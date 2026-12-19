# Development tasks. CI runs these same recipes, so `just ci` locally checks
# what CI checks (aside from Windows tests, `semver` which needs
# cargo-semver-checks, `test-pdfium` which needs pdfium-oracle, and `kani`
# which needs cargo-kani).

# Oldest supported Rust from Cargo.toml.
msrv := `grep -m1 '^rust-version' Cargo.toml | cut -d'"' -f2`

# Nightly toolchain used by `just fuzz`, overridable via FUZZ_TOOLCHAIN.
fuzz_toolchain := env("FUZZ_TOOLCHAIN", "nightly")

# The cfg the crate's fuzz-only code (`src/fuzz.rs` and what it reads) is
# compiled under, which every fuzz build here sets through RUSTFLAGS
# (cargo-fuzz keeps a RUSTFLAGS it's given, after its own flags). It's the
# crate's own, not cargo-fuzz's `--cfg fuzzing`, which cargo-fuzz sets on
# every crate it builds: a project that fuzzes its own code and depends on
# ccitt doesn't compile ccitt's.
fuzz_cfg := "--cfg ccitt_fuzzing"

# How to install the pdfium-oracle release `just test-pdfium` and `just
# pdfium-answers` run: the version pdfium-oracle.lock's `tool` names, which
# CI installs through the tool's action.
pdfium_oracle_install := "cargo install --locked --git https://github.com/sheaf-pdf/pdfium-oracle --tag v0.1.0"

# List available recipes.
default:
    @just --list --unsorted

# Run local CI checks (excludes `semver`, `test-libtiff`, `test-pdfium`, and `kani`).
ci: fmt clippy fuzzing test doc no-std package msrv

# Check formatting across the crate, fuzz targets, and Kani harnesses.
fmt:
    cargo fmt --all -- --check
    cargo fmt --manifest-path fuzz/Cargo.toml -- --check
    cargo fmt --manifest-path kani/Cargo.toml -- --check

# Lint the crate and all test/bench targets.
clippy:
    cargo clippy --locked --all-targets -- -D warnings
    cargo clippy --locked --lib -- -D warnings

# Run unit and integration tests through cargo-nextest (pass extra args as needed).
test-unit *args="":
    cargo nextest run --locked {{ args }}

# Run all unit/integration tests and doctests.
test:
    cargo nextest run --locked
    RUSTDOCFLAGS="-D warnings" cargo test --locked --doc

# Cross-check encoding and decoding against libtiff's `tiffcp` (install
# `libtiff-tools`, or set `CCITT_TIFFCP`).
test-libtiff:
    #!/usr/bin/env bash
    set -euo pipefail
    tiffcp=${CCITT_TIFFCP:-$(command -v tiffcp || true)}
    if [ -z "$tiffcp" ]; then
        echo "no tiffcp: install libtiff-tools, or name one in CCITT_TIFFCP" >&2
        exit 2
    fi
    echo "tiffcp: $tiffcp, $("$tiffcp" -h 2>&1 | sed -n 1p)"
    CCITT_TIFFCP="$tiffcp" cargo test --locked --test libtiff -- --ignored --nocapture --test-threads 1

# Hold the PDFium cases (`tests/pdfium`) to PDFium itself, at the build
# pdfium-oracle.lock pins: fetch and verify it into target/, check that
# `cases.py` writes the cases as kept and every `as of chromium/N` names the
# build, and ask every case again. Needs pdfium-oracle on PATH (see
# `pdfium_oracle_install` above), or named in `PDFIUM_ORACLE`.
test-pdfium:
    #!/usr/bin/env bash
    set -euo pipefail
    oracle=${PDFIUM_ORACLE:-$(command -v pdfium-oracle || true)}
    if [ -z "$oracle" ]; then
        echo "no pdfium-oracle: install it with \`{{ pdfium_oracle_install }}\`, or name one in PDFIUM_ORACLE" >&2
        exit 2
    fi
    echo "pdfium-oracle: $oracle, $("$oracle" --version)"
    "$oracle" fetch
    "$oracle" cases
    "$oracle" check

# Write the PDFium cases again from `tests/pdfium/cases.py`, and record
# PDFium's answer to each at the build pdfium-oracle.lock pins
# (`chromium-N.txt`), for `git diff` to show what moved. Needs
# pdfium-oracle, as `test-pdfium` does.
pdfium-answers:
    #!/usr/bin/env bash
    set -euo pipefail
    oracle=${PDFIUM_ORACLE:-$(command -v pdfium-oracle || true)}
    if [ -z "$oracle" ]; then
        echo "no pdfium-oracle: install it with \`{{ pdfium_oracle_install }}\`, or name one in PDFIUM_ORACLE" >&2
        exit 2
    fi
    echo "pdfium-oracle: $oracle, $("$oracle" --version)"
    "$oracle" cases --write
    "$oracle" record

# Build fuzz targets and lint the fuzz-only code (`fuzz_cfg`) on stable.
fuzzing:
    RUSTFLAGS="{{ fuzz_cfg }}" cargo check --locked --manifest-path fuzz/Cargo.toml --target-dir target/fuzzing
    RUSTFLAGS="{{ fuzz_cfg }}" cargo clippy --locked --lib --target-dir target/fuzzing -- -D warnings

# Build public and private API documentation, failing on warnings.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --document-private-items

# Verify `#![no_std]` + `alloc` and 32-bit `usize` compilation.
no-std:
    cargo build --locked --target thumbv6m-none-eabi
    cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings

# Verify the library compiles (host and `no_std`) on the declared MSRV
# (`rust-version`). Full tests depend on `hayro-ccitt` (dev-dependency only,
# MSRV 1.92) and run on stable via `just test`.
msrv:
    cargo +{{ msrv }} build --locked --lib
    cargo +{{ msrv }} build --locked --lib --target thumbv6m-none-eabi

# Run Kani formal verification harnesses (requires `cargo-kani`).
kani:
    cargo kani --manifest-path kani/Cargo.toml

# Package the crate as `cargo publish` would, in an isolated target directory
# and CARGO_HOME, and verify its contents and packaged manifest.
package:
    #!/usr/bin/env bash
    set -euo pipefail
    dir=$PWD/target/ccitt-package
    rm -rf "$dir"
    cargo_home=${CARGO_HOME:-$HOME/.cargo}
    mkdir -p "$dir/cargo-home/registry/src"
    for f in config.toml config; do
        if [ -e "$cargo_home/$f" ]; then ln -s "$cargo_home/$f" "$dir/cargo-home/$f"; fi
    done
    for d in index cache; do
        if [ -d "$cargo_home/registry/$d" ]; then ln -s "$cargo_home/registry/$d" "$dir/cargo-home/registry/$d"; fi
    done
    for s in "$cargo_home"/registry/src/index.*; do
        if [ -e "$s" ]; then ln -s "$s" "$dir/cargo-home/registry/src/"; fi
    done
    CARGO_HOME="$dir/cargo-home" CARGO_TARGET_DIR="$dir" cargo publish --dry-run --locked
    CARGO_HOME="$dir/cargo-home" CARGO_TARGET_DIR="$dir" cargo package --list --locked > "$dir/files.txt"
    kinds='src/.*\.rs|README\.md|CHANGELOG\.md|LICENSE-APACHE|LICENSE-MIT|Cargo\.toml|Cargo\.toml\.orig|Cargo\.lock|\.cargo_vcs_info\.json'
    if grep -v -E "^($kinds)\$" "$dir/files.txt"; then
        echo "the package holds unexpected files (above)" >&2
        exit 1
    fi
    for required in LICENSE-APACHE LICENSE-MIT README.md CHANGELOG.md Cargo.toml; do
        if ! grep -q -x -F "$required" "$dir/files.txt"; then
            echo "the package lacks required file: $required" >&2
            exit 1
        fi
    done
    manifest=("$dir"/package/ccitt-*/Cargo.toml)
    if [ "${#manifest[@]}" -ne 1 ] || [ ! -f "${manifest[0]}" ]; then
        echo "no packaged manifest under $dir/package to read" >&2
        exit 1
    fi
    if grep -q '^\[\[bench\]\]' "${manifest[0]}"; then
        echo "the packaged manifest declares a benchmark the package doesn't hold" >&2
        exit 1
    fi
    rm -rf "$dir"

# Check the public API against the version published on crates.io using
# cargo-semver-checks. Pre-release alphas are held unchanged once published,
# while an unpublished version passes.
semver:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
    tmp=$(mktemp)
    trap 'rm -f "$tmp"' EXIT
    status=$(curl -sS --connect-timeout 15 --max-time 60 -o "$tmp" -w '%{http_code}' "https://index.crates.io/cc/it/ccitt")
    if [ "$status" = "404" ]; then
        echo "ccitt $version isn't on crates.io yet: unpublished"
    elif [ "$status" != "200" ]; then
        echo "index.crates.io returned HTTP $status for ccitt" >&2
        exit 1
    elif [[ "$version" == *-* ]]; then
        if grep -qF "\"vers\":\"$version\"" "$tmp"; then
            cargo semver-checks check-release --baseline-version "$version" --release-type patch
        else
            echo "ccitt $version isn't on crates.io yet: next pre-release, whose CHANGELOG says what changed"
        fi
    else
        cargo semver-checks check-release
    fi

# Fuzz a target (`ccitt`, `group3`, or `ccitt_pdfium`) under libFuzzer.
fuzz target="ccitt" seconds="60":
    #!/usr/bin/env bash
    set -euo pipefail
    host=$(rustc -vV | sed -n 's/^host: //p')
    case "{{ target }}" in
    ccitt|group3|ccitt_pdfium)
        RUSTFLAGS="{{ fuzz_cfg }} ${RUSTFLAGS:-}" cargo +{{ fuzz_toolchain }} fuzz run --target "$host" "{{ target }}" -- -max_total_time={{ seconds }} -timeout=10
        ;;
    *)
        echo "just fuzz: ccitt, group3, or ccitt_pdfium" >&2
        exit 2
        ;;
    esac

# Minimize a fuzz target's corpus in fuzz/corpus.
fuzz-cmin target="ccitt":
    RUSTFLAGS="{{ fuzz_cfg }} ${RUSTFLAGS:-}" cargo +{{ fuzz_toolchain }} fuzz cmin --target "$(rustc -vV | sed -n 's/^host: //p')" "{{ target }}"
