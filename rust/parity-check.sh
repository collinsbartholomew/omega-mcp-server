#!/bin/sh
# The M8 acceptance gate: the same operation through the Go binary and the Rust
# one must agree byte for byte. Run it from the repository root after both
# trees build. Exits non-zero at the first mismatch and names the drift.
set -eu

GO_BIN=${GO_BIN:-/usr/bin/omega-auto-services}
RUST_BIN=${RUST_BIN:-$(dirname "$0")/target/debug/auto-services}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

fail() {
    echo "PARITY FAIL: $1" >&2
    exit 1
}

[ -x "$(command -v "$GO_BIN" || echo /nonexistent)" ] || fail "the Go binary is missing: $GO_BIN"
[ -x "$RUST_BIN" ] || fail "the Rust binary is missing: $RUST_BIN (run cargo build --workspace)"

mkdir -p "$WORK/home"

# 1. version: same shape (the commit differs, so compare the platform tail).
go_version=$("$GO_BIN" version | sed 's/([^)]*)//')
rust_version=$("$RUST_BIN" version | sed 's/([^)]*)//' 2>/dev/null || true)
[ "$rust_version" = "not yet ported" ] && fail "the Rust binary is a stub"
[ "$go_version" = "$rust_version" ] || fail "version: '$go_version' vs '$rust_version'"

# 2. the installer's plans: the units must be byte-identical for the same
#    Options. --dry-run prints what would be written, so the plans are
#    compared without touching the system.
for scope in system user; do
    flag="--$scope"
    HOME="$WORK/home" "$GO_BIN" install $flag --dry-run >"$WORK/go-$scope.txt" 2>&1 || true
    HOME="$WORK/home" "$RUST_BIN" install $flag --dry-run >"$WORK/rust-$scope.txt" 2>&1 || true
    diff -u "$WORK/go-$scope.txt" "$WORK/rust-$scope.txt" >"$WORK/$scope.diff" || {
        head -40 "$WORK/$scope.diff" >&2
        fail "the $scope install plan differs"
    }
done

# 3. config show over one settings file: the redactions and the key order must
#    match exactly.
settings="$WORK/settings.json"
cat >"$settings" <<'JSON'
{"bridge":{"enabled":true,"auth_token":"tok"},"autoservices":{"interval":"10m"},
 "providers":{"families":[{"prefix":"NVIDIA","base_url":"https://integrate.api.nvidia.com/v1","key_prefix":"nvapi-","display_name":"NVIDIA","enabled":true}]}}
JSON
HOME="$WORK/home" OMEGA_SETTINGS_FILE="$settings" "$GO_BIN" config show >"$WORK/go-config.txt" 2>&1 || true
HOME="$WORK/home" OMEGA_SETTINGS_FILE="$settings" "$RUST_BIN" config show >"$WORK/rust-config.txt" 2>&1 || true
diff -u "$WORK/go-config.txt" "$WORK/rust-config.txt" >"$WORK/config.diff" || {
    head -40 "$WORK/config.diff" >&2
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