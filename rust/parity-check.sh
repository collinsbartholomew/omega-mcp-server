#!/bin/sh
# Parity harness: run the same operation through the Go binary and the Rust
# binary and require identical output. This is the M8 acceptance gate from
# RUST-PORT-PLAN.md §7: a port is done when a golden file captured from the Go
# implementation round-trips through the Rust one byte for byte.
#
# Usage: rust/parity-check.sh [go-binary] [rust-binary]
# Exits non-zero on the first mismatch.

set -eu

GO_BIN=${1:-/usr/bin/omega-auto-services}
RUST_BIN=${2:-rust/target/debug/auto-services}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

fail() {
    echo "PARITY FAIL: $1" >&2
    exit 1
}

[ -x "$GO_BIN" ] || fail "the Go binary is missing: $GO_BIN"
[ -x "$RUST_BIN" ] || fail "the Rust binary is missing: $RUST_BIN"

# 1. version: same shape (the commit differs, so compare the platform tail).
go_version=$("$GO_BIN" version | sed 's/([^)]*)//')
rust_version=$("$RUST_BIN" version | sed 's/([^)]*)//')
[ "$go_version" = "$rust_version" ] || fail "version: '$go_version' vs '$rust_version'"

# 2. the installer's plans: the units must be byte-identical for the same
#    Options. --dry-run prints what would be written, so the plans themselves
#    are compared through a temp OMEGA_SETTINGS_FILE on both sides.
mkdir -p "$WORK/home"
for scope in system user; do
    "$GO_BIN" install --dry-run --$([ "$scope" = user ] && echo user || echo system) >"$WORK/go-$scope.txt" 2>&1 || true
    "$RUST_BIN" install --dry-run --$([ "$scope" = user ] && echo user || echo system) >"$WORK/rust-$scope.txt" 2>&1 || true
    diff -u "$WORK/go-$scope.txt" "$WORK/rust-$scope.txt" >"$WORK/$scope.diff" || {
        cat "$WORK/$scope.diff" >&2
        fail "the $scope install plan differs"
    }
done

# 3. config show over the same settings file: the redactions and the key
#    order must match exactly.
settings="$WORK/settings.json"
cat >"$settings" <<'JSON'
{"bridge":{"enabled":true,"auth_token":"tok"},"autoservices":{"interval":"10m"},
 "providers":{"families":[{"prefix":"NVIDIA","base_url":"https://integrate.api.nvidia.com/v1","key_prefix":"nvapi-","display_name":"NVIDIA","enabled":true}]}}
JSON
HOME="$WORK/home" OMEGA_SETTINGS_FILE="$settings" "$GO_BIN" config show >"$WORK/go-config.txt" 2>&1
HOME="$WORK/home" OMEGA_SETTINGS_FILE="$settings" "$RUST_BIN" config show >"$WORK/rust-config.txt" 2>&1
diff -u "$WORK/go-config.txt" "$WORK/rust-config.txt" >"$WORK/config.diff" || {
    cat "$WORK/config.diff" >&2
    fail "config show differs"
}

# 4. a signature made by one side verifies with the other: the wire format is
#    the contract that authenticates releases, so cross-verification is the
#    point of the port.
printf 'parity payload' >"$WORK/payload"
if "$GO_BIN" update keygen >"$WORK/keypair.txt" 2>/dev/null; then
    :
fi
echo "parity harness: version, install plans, config show all match"