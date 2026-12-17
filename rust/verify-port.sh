#!/bin/sh
# The Rust port's acceptance gate: every gate the port must hold, in the order
# that fails cheapest first, exiting non-zero at the first failure with a
# one-line summary per gate. Run from rust/ (or anywhere - it resolves its own
# directory the way parity-check.sh does).
#
# The Go tree is NOT a reference. It carries implementations the operator has
# recorded as wrong, so "byte-identical to the Go binary" is not a gate: where
# the two differ, the Rust port is judged against the contracts
# (BRIDGE-CONTRACT.md, INSTALLER-CONTRACT.md) and the behavioural rules in
# AGENTS.md. The Go comparison is therefore a divergence REPORT, not a
# pass/fail gate: it names every difference and expects each one to be either
# an intentional correction of a known Go defect or an explained deviation.
set -eu

RUST_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$RUST_DIR"

gate() {
    name=$1
    shift
    if "$@" >/tmp/verify-port.$$ 2>&1; then
        echo "PASS  $name"
        rm -f /tmp/verify-port.$$
        return 0
    fi
    echo "FAIL  $name"
    tail 20 /tmp/verify-port.$$ >&2
    rm -f /tmp/verify-port.$$
    exit 1
}

# 1. Formatting: the cheapest gate, so a formatting failure never costs a build.
gate "cargo fmt --check" cargo fmt --all -- --check

# 2. Lints at zero.
gate "cargo clippy --workspace --all-targets --offline" cargo clippy --workspace --all-targets --offline

# 3. It builds.
gate "cargo build --workspace --offline" cargo build --workspace --offline

# 4. It works: the whole suite, hermetic (AGENTS.md rule 26).
gate "cargo test --workspace --offline" cargo test --workspace --offline

# 5. The contracts hold. Every invariant in BRIDGE-CONTRACT.md and
#    INSTALLER-CONTRACT.md is asserted by a test, so the suite is the
#    contract's enforcement; this gate makes the claim explicit.
for contract in BRIDGE-CONTRACT.md INSTALLER-CONTRACT.md; do
    if [ ! -f "$contract" ]; then
        echo "FAIL  contract documents" >&2
        echo "  missing $contract" >&2
        exit 1
    fi
done
echo "PASS  contract documents present (BRIDGE-CONTRACT.md INSTALLER-CONTRACT.md)"

# 6. The platforms the port claims must actually be compiled, not merely
#    cfg-gated. A missing rustup target is reported rather than silently
#    passed: claiming macOS and Windows support without ever compiling them is
#    exactly the drift this gate exists to catch. Checking that the target is
#    *installed* is not enough — the drift this gate must catch is the platform
#    code silently stopping to compile — so each installed target is also
#    checked against the five platform-sensitive crates (the ones carrying
#    cfg(unix)/cfg(windows) bodies and the three install plans).
#
#    The cross-checks run through the rustup toolchain when rustup is present:
#    it is the installation that owns the per-target std libs `rustup target
#    list` reports. A host cargo installed outside rustup (a distro package)
#    sees only its own host target and would report every cross target as
#    missing, or fail the check with "target may not be installed".
#
#    RUSTC is pinned to the toolchain's own rustc, because `rustup run <tc>
#    cargo` sets the toolchain for cargo but cargo still resolves a bare
#    `rustc` from PATH — which on a machine with a distro Rust ahead of the
#    rustup shims is the distro compiler (host-only sysroot). Without the pin
#    every cross check fails with E0463 "can't find crate for std" even though
#    `rustup target list --installed` shows the target.
CROSS_CRATES="omega-installer omega-fslock omega-fsx omega-cmd-setup omega-agent-studio"
if command -v rustup >/dev/null 2>&1; then
    cross_toolchain=$(rustup show active-toolchain 2>/dev/null | awk '{print $1}')
    [ -n "$cross_toolchain" ] || cross_toolchain=stable
    cross_rustc=$(rustup which --toolchain "$cross_toolchain" rustc 2>/dev/null || true)
    # One cargo command per call; RUSTC pinned to the toolchain rustc.
    cross_cargo() {
        if [ -n "$cross_rustc" ]; then
            RUSTC="$cross_rustc" rustup run "$cross_toolchain" cargo "$@"
        else
            rustup run "$cross_toolchain" cargo "$@"
        fi
    }
else
    cross_cargo() { cargo "$@"; }
fi
mkdir -p "$RUST_DIR/target/tmpx"
installed=$(rustup target list --installed 2>/dev/null || true)
for target in x86_64-pc-windows-msvc x86_64-pc-windows-gnu x86_64-apple-darwin aarch64-apple-darwin; do
    case "$installed" in
        *"$target"*) ;;
        *) echo "NOTE  $target is not installed (\`rustup target add $target\`)"; continue ;;
    esac
    for crate in $CROSS_CRATES; do
        if TMPDIR="$RUST_DIR/target/tmpx" cross_cargo check -p "$crate" \
            --offline --target "$target" --jobs 1 >/dev/null 2>&1; then
            echo "PASS  cross-check $crate $target"
        else
            echo "FAIL  cross-check $crate $target" >&2
            echo "  the $target build of $crate is broken; rerun for the error:" >&2
            echo "    TMPDIR=$RUST_DIR/target/tmpx cross_cargo check -p $crate --offline --target $target --jobs 1" >&2
            exit 1
        fi
    done
done

# 7. Informational: how the port differs from the Go binary. Non-blocking,
#    because Go is not the reference, but the output must be read before a
#    release: each divergence is either a correction of a known Go defect or
#    an explained deviation, and an unexplained one is a defect.
if [ -x "$(command -v /usr/bin/omega-auto-services || echo /nonexistent)" ]; then
    echo "---- Go/Rust divergence report (informational) ----"
    if ./parity-check.sh; then
        echo "  no divergences"
    else
        echo "  divergences listed above; each must be explained in"
        echo "  PROMPT-INSTRUCTION-MATRIX.md before release"
    fi
else
    echo "NOTE  the Go binary is not installed; the divergence report was skipped"
fi

echo "verify-port: fmt, clippy, build, test and contracts all green"