#!/usr/bin/env bash
# Run a crate's tests on the remote build box instead of on the workstation.
#
# WHY THIS EXISTS. The workstation runs the operator's live service and other
# work, so its load average sits between 18 and 78 and its free memory has been
# observed as low as 141 MB. AGENTS.md rule 53 forbids a build or sweep under
# that load, which for most of the day meant no verification at all: the fleet
# spent hours unable to compile the crate it was fixing. The build box is a KVM
# guest with 8 GB and 4 cores that is otherwise idle, and the same
# `cargo check -p omega-settings` that took 7.35 s locally takes 1.55 s there.
#
# WHAT THIS DOES NOT DO. It never builds the workspace and never runs
# `cargo clean` unasked; "no full builds" is the operator's standing rule and
# this script is no exception. It syncs, runs the one target you name, and
# reports. Reclaiming disk is a separate, deliberate step at the bottom.
#
# USAGE
#   OMEGA_BUILD_HOST=user@host ./rust/remote-test.sh check  omega-agent-studio
#   OMEGA_BUILD_HOST=user@host ./rust/remote-test.sh test   omega-agent-studio --lib
#   OMEGA_BUILD_HOST=user@host ./rust/remote-test.sh sync
#   OMEGA_BUILD_HOST=user@host ./rust/remote-test.sh reclaim
#
# The host is read from the environment rather than written here on purpose:
# this file is committed, and a credential-bearing hostname does not belong in
# history. Set OMEGA_BUILD_HOST and OMEGA_BUILD_PORT (default 2222) in the
# environment, or in an untracked file you source yourself.
#
# STORAGE. Each crate's check artifacts land in one shared target/ directory,
# which reached 866 MB after a single crate. On a 20 GB volume that is fine for
# a day of testing and not fine for a week, so `reclaim` exists and the script
# prints the target's size after every run so the growth is visible.

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "$HERE")"
PORT="${OMEGA_BUILD_PORT:-2222}"
REMOTE_DIR="${OMEGA_BUILD_DIR:-/data/home/omega-build/rust}"
SSH_OPTS=(-p "$PORT" -o BatchMode=yes -o ConnectTimeout=15)

if [[ -z "${OMEGA_BUILD_HOST:-}" ]]; then
    echo "OMEGA_BUILD_HOST is not set." >&2
    echo "Usage: OMEGA_BUILD_HOST=user@host $0 <check|test|sync|reclaim> [crate] [args...]" >&2
    exit 2
fi

remote() {
    ssh "${SSH_OPTS[@]}" "$OMEGA_BUILD_HOST" "$@"
}

# Push the working tree out. target/, the vendored client clones and the
# research corpora are excluded: the first two are build output and the second
# two are 1.8 GB of third-party source the Rust tests never read.
sync_tree() {
    echo "syncing $REPO_ROOT/rust -> $OMEGA_BUILD_HOST:$REMOTE_DIR"
    rsync -az --delete \
        --exclude 'target/' \
        --exclude 'repos-src/' \
        --exclude '.oss-src/' \
        --exclude '*.db' \
        -e "ssh ${SSH_OPTS[*]}" \
        "$REPO_ROOT/rust/" "$OMEGA_BUILD_HOST:$REMOTE_DIR/"
}

show_storage() {
    remote "cd $REMOTE_DIR && du -sh target 2>/dev/null | awk '{print \"target: \" \$1}'" || true
    remote 'df -h /data | tail -1 | awk "{print \"disk free: \" \$4}"' || true
}

case "${1:-}" in
    sync)
        sync_tree
        show_storage
        ;;
    check | test)
        # Read every positional BEFORE shifting. `shift 2` on a two-argument
        # invocation leaves no positional parameters at all, and `set -u` makes
        # any later `$1` a hard failure rather than an empty string - which is
        # what happened the first time this ran. `"${@:3}"` is safe when the
        # slice is empty, so the trailing-args case needs no special handling.
        verb="$1"
        target="${2:?name a crate, e.g. omega-agent-studio}"
        extra="${@:3}"
        sync_tree
        if [[ "$verb" == "check" ]]; then
            remote "cd $REMOTE_DIR && time cargo check -p $target --jobs 2 $extra"
        else
            remote "cd $REMOTE_DIR && time cargo test -p $target --jobs 2 $extra"
        fi
        show_storage
        ;;
    reclaim)
        # Remove the build artifacts and nothing else. The source tree, the
        # Cargo.lock and the registry cache all stay: throwing away the lock
        # would make the next run resolve versions differently, and the
        # registry cache is what makes a fetch-free run possible.
        echo "reclaiming build artifacts under $REMOTE_DIR/target"
        remote "cd $REMOTE_DIR && rm -rf target && echo removed"
        show_storage
        ;;
    *)
        echo "usage: $0 <check|test|sync|reclaim> [crate] [args...]" >&2
        exit 2
        ;;
esac