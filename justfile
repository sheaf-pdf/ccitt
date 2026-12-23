# Development tasks. Every job of CI runs one of these recipes, so a local
# `just ci` checks what CI checks of every pull request but what `ci` says
# it leaves out. Each recipe builds where CARGO_TARGET_DIR says, `target/`
# by default; a tool that doesn't read it (cargo-fuzz, cargo-kani, the
# package's verification, pdfium-oracle's fetch) is given a folder under
# it.
#
# Every recipe's cargo builds without incremental state, as CI's does;
# CARGO_INCREMENTAL set by the caller wins.
export CARGO_INCREMENTAL := env("CARGO_INCREMENTAL", "0")

# Where the recipes build: CARGO_TARGET_DIR, or target/ beside this file.
target_dir := absolute_path(env("CARGO_TARGET_DIR", "target"))

# The oldest Rust supported: Cargo.toml's `rust-version`.
msrv := `sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1`

# The nightly the fuzz targets build on, and `unlocked`'s minimal versions
# are checked on: CI's, pinned, or the toolchain FUZZ_TOOLCHAIN names.
fuzz_toolchain := env("FUZZ_TOOLCHAIN", "nightly-2026-10-16")

# The cfg the crate's fuzz-only code (`src/fuzz.rs` and what it reads) is
# compiled under, which every fuzz build here sets through RUSTFLAGS
# (cargo-fuzz keeps a RUSTFLAGS it's given, after its own flags). It's the
# crate's own, not cargo-fuzz's `--cfg fuzzing`, which cargo-fuzz sets on
# every crate it builds: a project that fuzzes its own code and depends on
# ccitt doesn't compile ccitt's.
fuzz_cfg := "--cfg ccitt_fuzzing"

# The pdfium-oracle `test-pdfium` and `pdfium-answers` run: the one
# PDFIUM_ORACLE names, or the one on PATH, held to the version
# pdfium-oracle.lock's `tool` names, which CI installs through the tool's
# action (`pdfium-action` holds the action's tag to it).
pdfium_oracle := env("PDFIUM_ORACLE", "pdfium-oracle")
pdfium_oracle_version := `sed -n 's/^tool[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' pdfium-oracle.lock | head -n 1`
pdfium_build := `sed -n 's/^build[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' pdfium-oracle.lock | head -n 1`

# List the recipes.
default:
    @just --list --unsorted

# Everything CI runs on every pull request but four jobs: the tests on
# Windows, a Windows runner's; the fuzz targets' live fuzzing (`fuzz`, a
# target at a time); and `audit` and `unlocked`, which ask the advisory
# database and the registry as they are that day, so their result is that
# day's and not the tree's. Needs cargo-nextest, libtiff's `tiffcp`
# (libtiff-tools), cargo-semver-checks, cargo-kani, pdfium-oracle and
# Python 3, the MSRV toolchain, and the thumbv6m-none-eabi target (for
# stable and the MSRV) and wasm32-unknown-unknown.
ci: fmt clippy fuzzing test test-libtiff exhaustive doc no-std msrv package semver pdfium-action test-pdfium kani

# Check the formatting of the crate (its tests and benchmarks among it),
# of the fuzz targets and of the Kani harnesses.
fmt:
    cargo fmt --all -- --check
    cargo fmt --all --manifest-path fuzz/Cargo.toml -- --check
    cargo fmt --all --manifest-path kani/Cargo.toml -- --check

# Lint the crate with every target, then the library alone.
clippy:
    cargo clippy --locked --all-targets -- -D warnings
    cargo clippy --locked --lib -- -D warnings

# Build the fuzz targets and lint them, then lint the library with its
# fuzz-only code (`fuzz_cfg`), on stable.
fuzzing:
    RUSTFLAGS="{{ fuzz_cfg }}" cargo check --locked --manifest-path fuzz/Cargo.toml --target-dir "{{ target_dir }}/fuzzing"
    RUSTFLAGS="{{ fuzz_cfg }}" cargo clippy --locked --manifest-path fuzz/Cargo.toml --all-targets --target-dir "{{ target_dir }}/fuzzing" -- -D warnings
    RUSTFLAGS="{{ fuzz_cfg }}" cargo clippy --locked --lib --target-dir "{{ target_dir }}/fuzzing" -- -D warnings

# Run the unit and integration tests through cargo-nextest (extra
# arguments pass through).
test-unit *args="":
    cargo nextest run --locked {{ args }}

# Run every test, then the doctests (the README's among them).
test:
    cargo nextest run --locked
    RUSTDOCFLAGS="-D warnings" cargo test --locked --doc

# The exhaustive test too long for the default suite, alone: every pair of
# rows at widths 11 and 12, 20,971,520 pages, coded in Group 4 within
# `max_encoded_len` and decoded back, in release (about 15 s on one
# thread). The default suite holds every pair to width 10.
exhaustive:
    cargo test --locked --release --lib -- --ignored --exact encoder::tests::every_pair_of_rows_at_width_11_and_12_round_trips_within_bound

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

# Build the documentation of the public items, then of the private ones
# too, failing on a warning.
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --document-private-items

# Build the library without std, for a target that has none
# (thumbv6m-none-eabi, whose `usize` is 32 bits), and lint it for
# wasm32-unknown-unknown.
no-std:
    cargo build --locked --lib --target thumbv6m-none-eabi
    cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings

# On the MSRV (Cargo.toml's `rust-version`, which must be installed with
# the thumbv6m-none-eabi target): build the library for the host and
# without std, then run every test and doctest. hayro-ccitt, a
# dev-dependency, says Rust 1.92 and builds on the MSRV, hence
# `--ignore-rust-version`.
msrv:
    cargo +{{ msrv }} build --locked --lib
    cargo +{{ msrv }} build --locked --lib --target thumbv6m-none-eabi
    cargo +{{ msrv }} test --locked --ignore-rust-version

# Package the crate as `cargo publish` would, in a folder of its own under
# the target directory and an isolated CARGO_HOME; check that the package
# holds only the files a user needs and its manifest no benchmark; then
# run the tests the package holds, its unit tests and doctests, in the
# package as crates.io would get it. The builds keep no debug info
# (CARGO_PROFILE_DEV_DEBUG=0 unless set). The dry run asks the registry,
# so it needs the network, and a tree with every change committed.
package:
    #!/usr/bin/env bash
    set -euo pipefail
    dir="{{ target_dir }}/package"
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
    export CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG:-0}
    CARGO_HOME="$dir/cargo-home" CARGO_TARGET_DIR="$dir" cargo publish --dry-run --locked
    CARGO_HOME="$dir/cargo-home" CARGO_TARGET_DIR="$dir" cargo package --list --locked > "$dir/files.txt"
    kinds='src/.*\.rs|README\.md|CHANGELOG\.md|LICENSE-APACHE|LICENSE-MIT|Cargo\.toml|Cargo\.toml\.orig|Cargo\.lock|\.cargo_vcs_info\.json'
    if grep -v -E "^($kinds)\$" "$dir/files.txt"; then
        echo "the package holds unexpected files (above)" >&2
        exit 1
    fi
    for required in LICENSE-APACHE LICENSE-MIT README.md CHANGELOG.md Cargo.toml Cargo.lock src/lib.rs; do
        if ! grep -q -x -F "$required" "$dir/files.txt"; then
            echo "the package lacks a file it needs: $required" >&2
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
    # The package the dry run unpacked and built: its unit tests and
    # doctests, from its own manifest and lock. A test that reads a file
    # the package doesn't hold (tests/pdfium) says so and passes.
    CARGO_HOME="$dir/cargo-home" CARGO_TARGET_DIR="$dir" cargo test --locked --manifest-path "${manifest[0]}"
    echo "package: $(wc -l < "$dir/files.txt") files, and its tests passed"
    rm -rf "$dir"

# Check the public API against the version on crates.io with
# cargo-semver-checks. A version not on crates.io passes, said so: the
# first release, or the next pre-release, whose CHANGELOG says what
# changed. A pre-release on crates.io is held unchanged.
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
            echo "ccitt $version isn't on crates.io yet: the next pre-release, whose CHANGELOG says what changed"
        fi
    else
        cargo semver-checks check-release
    fi

# Hold the tag of each use of pdfium-oracle's action in the workflows to
# the version pdfium-oracle.lock's `tool` names. The action installs the
# lock's version whatever its own tag, so a bump of one alone would go
# unseen: the action's steps of one version installing the tool of
# another.
pdfium-action:
    #!/usr/bin/env bash
    set -euo pipefail
    version="{{ pdfium_oracle_version }}"
    if [ -z "$version" ]; then
        echo "pdfium-oracle.lock names no pdfium-oracle version (tool = \"X.Y.Z\")" >&2
        exit 2
    fi
    uses=$(grep -H -n -E '^[[:space:]-]*uses:[[:space:]]*sheaf-pdf/pdfium-oracle([/@]|[[:space:]]*$)' .github/workflows/*.yml || true)
    if [ -z "$uses" ]; then
        echo "no workflow uses sheaf-pdf/pdfium-oracle's action" >&2
        exit 1
    fi
    other=$(printf '%s\n' "$uses" | grep -v -E "uses:[[:space:]]*sheaf-pdf/pdfium-oracle@v${version//./\\.}[[:space:]]*(#.*)?$" || true)
    if [ -n "$other" ]; then
        printf '%s\n' "$other" >&2
        echo "pdfium-oracle's action is used above at another tag than v$version, which pdfium-oracle.lock's tool names" >&2
        exit 1
    fi
    echo "pdfium-oracle's action: v$version, the lock's tool, at each of its $(printf '%s\n' "$uses" | wc -l) uses"

# Hold the PDFium set (tests/pdfium) to PDFium itself, at the build
# pdfium-oracle.lock pins (`_pdfium` says which library): `cases.py`
# writing the cases as kept and every `as of chromium/N` naming the build;
# every case asked again and its answer the one recorded at that build;
# then the test that holds the decoder to those answers.
test-pdfium:
    #!/usr/bin/env bash
    set -euo pipefail
    lib=$("{{ just_executable() }}" _pdfium)
    cache=$(dirname "$(dirname "$(dirname "$lib")")")
    "{{ pdfium_oracle }}" cases
    "{{ pdfium_oracle }}" check --lib "$lib" --build "{{ pdfium_build }}" --cache "$cache"
    cargo test --locked --test pdfium

# Write the PDFium cases again from `tests/pdfium/cases.py`, and record
# PDFium's answer to each at the build pdfium-oracle.lock pins
# (`chromium-N.txt`), for `git diff` to show what moved: when cases are
# added, and at a bump, once each answer that moved has been read.
pdfium-answers:
    #!/usr/bin/env bash
    set -euo pipefail
    lib=$("{{ just_executable() }}" _pdfium)
    cache=$(dirname "$(dirname "$(dirname "$lib")")")
    "{{ pdfium_oracle }}" cases --write
    "{{ pdfium_oracle }}" record --lib "$lib" --build "{{ pdfium_build }}" --cache "$cache"

# The pdfium-oracle held to the lock's version, and the library of the
# lock's build, printed: the one PDFIUM_ORACLE_LIB names, which
# `pdfium-oracle fetch` fetched and verified into a cache of its own (its
# path the cache's pdfium-N/lib/), so that nothing is fetched again; or
# the one fetched and verified into the target directory.
_pdfium:
    #!/usr/bin/env bash
    set -euo pipefail
    version="{{ pdfium_oracle_version }}"
    if [ -z "$version" ] || [ -z "{{ pdfium_build }}" ]; then
        echo "pdfium-oracle.lock names no pdfium-oracle version (tool = \"X.Y.Z\") or no build" >&2
        exit 2
    fi
    install="cargo install --locked --git https://github.com/sheaf-pdf/pdfium-oracle --tag v$version"
    if ! command -v "{{ pdfium_oracle }}" >/dev/null; then
        echo "no pdfium-oracle: install it with \`$install\`, or name one in PDFIUM_ORACLE" >&2
        exit 2
    fi
    have=$("{{ pdfium_oracle }}" --version)
    echo "pdfium-oracle: $(command -v "{{ pdfium_oracle }}"), $have" >&2
    if [ "$have" != "pdfium-oracle $version" ]; then
        echo "pdfium-oracle.lock names pdfium-oracle $version: install it with \`$install\`, or name one in PDFIUM_ORACLE" >&2
        exit 2
    fi
    if [ -n "${PDFIUM_ORACLE_LIB:-}" ]; then
        realpath -e -- "$PDFIUM_ORACLE_LIB"
    else
        "{{ pdfium_oracle }}" fetch --cache "{{ target_dir }}"
    fi

# Prove the Kani harnesses (kani/, a workspace of its own outside the
# package, over the crate's public API) with cargo-kani.
kani:
    cargo kani --manifest-path kani/Cargo.toml --target-dir "{{ target_dir }}/kani"

# Fuzz a target for a while, on the fuzz nightly with cargo-fuzz, under
# AddressSanitizer: `ccitt`, Group 4's encoder and decoder, beside
# hayro-ccitt; `group3`, Group 3's likewise; or `ccitt_pdfium`, the
# decoder under PDFium's reading (fuzz/fuzz_targets says what each
# holds). From its corpus in fuzz/corpus/<target>, which it adds to.
# cargo-fuzz otherwise builds for the target it was itself built for,
# which may be musl, where the sanitizer can't run.
fuzz target="ccitt" seconds="60":
    #!/usr/bin/env bash
    set -euo pipefail
    host=$(rustc -vV | sed -n 's/^host: //p')
    case "{{ target }}" in
    ccitt|group3|ccitt_pdfium)
        RUSTFLAGS="{{ fuzz_cfg }} ${RUSTFLAGS:-}" cargo +{{ fuzz_toolchain }} fuzz run --target "$host" --target-dir "{{ target_dir }}/fuzz" "{{ target }}" -- -max_total_time={{ seconds }} -timeout=10
        ;;
    *)
        echo "just fuzz: ccitt, group3, or ccitt_pdfium" >&2
        exit 2
        ;;
    esac

# Cut a fuzz target's corpus in fuzz/corpus down to the inputs that keep
# what it covers, as CI's scheduled fuzzing does before keeping it.
fuzz-cmin target="ccitt":
    RUSTFLAGS="{{ fuzz_cfg }} ${RUSTFLAGS:-}" cargo +{{ fuzz_toolchain }} fuzz cmin --target "$(rustc -vV | sed -n 's/^host: //p')" --target-dir "{{ target_dir }}/fuzz" "{{ target }}"

# Check each lock against the RustSec advisory database with cargo-audit.
audit:
    cargo audit --file Cargo.lock
    cargo audit --file fuzz/Cargo.lock
    cargo audit --file kani/Cargo.lock

# What a user who resolves afresh gets, in a copy of the tree under the
# target directory, so the repository's lock is never touched: a fresh
# resolution on the MSRV builds the library for the host and without std;
# the dependencies at the least versions the manifest allows build the
# library (on the fuzz nightly, `-Z direct-minimal-versions`); and a fresh
# resolution's tests and doctests pass on stable.
unlocked:
    #!/usr/bin/env bash
    set -euo pipefail
    copy="{{ target_dir }}/unlocked/tree"
    rm -rf "$copy"
    mkdir -p "$copy"
    git ls-files -z | tar --null -T - -cf - | tar -xf - -C "$copy"
    cd "$copy"
    # The copy is a workspace of its own, so a target directory inside
    # another project's workspace doesn't take it in.
    printf '\n[workspace]\n' >> Cargo.toml
    export CARGO_TARGET_DIR="{{ target_dir }}/unlocked/build"
    rm -f Cargo.lock
    cargo +{{ msrv }} build --lib
    cargo +{{ msrv }} build --lib --target thumbv6m-none-eabi
    rm -f Cargo.lock
    cargo +{{ fuzz_toolchain }} -Z direct-minimal-versions check --lib
    rm -f Cargo.lock
    cargo nextest run
    RUSTDOCFLAGS="-D warnings" cargo test --doc
