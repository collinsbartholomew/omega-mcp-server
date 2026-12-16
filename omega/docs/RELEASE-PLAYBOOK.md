# Omega Agentic Studio — Release Playbook

This is the runbook for cutting an Omega release: version bump, dist artifacts,
signatures, OS packages, GitHub release, pinned update key, and post-release
verification. It is written for the release host (a Linux machine with the
repo checked out) and assumes the same commands are what CI runs in
`.github/workflows/release.yml` on every `v*` tag.

## Where commands run

- Git (tag, push): the repo root,
  `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER` (this is where `.git` lives;
  the Go module and `Makefile` live underneath it in `omega/`).
- Everything else (`make`, `omega-auto-services`, `gh`): inside `omega/`.

```
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER   # git
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega   # make, releases
```

## Conventions

- `VERSION` is a semantic version **without** a leading `v` (for example
  `1.4.1`, never `v1.4.1`). The git tag is `v1.4.1`.
- `make dist` derives `VERSION` from `git describe --tags --always --dirty`
  when you do not pass it. A dirty tree produces a `-dirty` version, so the
  tree **must be clean** before you tag.
- The private signing key never leaves the build host. The public key is base64
  text and is pinned in `update.public_key` in the settings file
  (`~/.config/omega/settings.json`, overridable with `OMEGA_SETTINGS_FILE`).

## Prerequisites

On the release host:

```
command -v go git gh rpmbuild zip python3 >/dev/null
```

- `rpmbuild` is optional: packages builds the deb and the Homebrew formula
  regardless, and skips the rpm when `rpmbuild` is missing.
- GitHub: `gh` authenticated (`gh auth status`) with permission to create
  releases in `collinsbartholomew/omega-agent-studio`.
- The release signing private key: either already on the build host
  (`$HOME/.omega/release-signing-key`, mode `0600`), or generated in Phase 3.

---

## Phase 1 — Bump the version and tag

Run from the repo root. The tree must be clean: the playbook fails otherwise
because `git describe` would append `-dirty` to the version.

```
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER
git status --short
git checkout master
git pull --ff-only
```

Set the version once and reuse it in every later step:

```
VERSION=1.4.1
TAG=v$VERSION
```

Commit any outstanding work, then tag and push:

```
git add -A
git commit -m "Prepare release $VERSION"

git tag -a "$TAG" -m "Omega $TAG"
git push origin master "$TAG"
```

What good looks like: `git status --short` prints nothing before the tag, and
`git ls-remote --tags origin | grep "$TAG"` shows the new tag.

> CI equivalent: `.github/workflows/release.yml` builds `make dist
> VERSION=...` on every `v*` push. This playbook is the manual form of that job
> plus the signing, packaging, and verification steps CI does not do.

---

## Phase 2 — Cut the dist artifacts

Run inside `omega/`:

```
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega
make dist VERSION=$VERSION
```

`make dist` cross-builds `media-mcp api worker auto-services` for
linux/darwin/windows x amd64/arm64 (CGO disabled), wraps each platform's set
plus `LICENSE`, `README.md` and `deploy/` into an archive, writes
`checksums.txt`, and runs `cmd/release-manifest` to write `latest.json` plus a
per-asset `.sha256` file.

Output: `dist/$VERSION/`

```
omega_$VERSION_linux_amd64.tar.gz
omega_$VERSION_linux_arm64.tar.gz
omega_$VERSION_darwin_amd64.tar.gz
omega_$VERSION_darwin_arm64.tar.gz
omega_$VERSION_windows_amd64.zip        (contains omega-setup.exe)
omega_$VERSION_windows_arm64.zip        (contains omega-setup.exe)
checksums.txt
latest.json
omega_$VERSION_linux_amd64.tar.gz.sha256   (one per archive, by release-manifest)
...
```

Verify the manifest names the new version:

```
cat dist/$VERSION/latest.json | grep '"version"'
# expect:  "version": "1.4.1",
```

---

## Phase 3 — Sign every artifact

Signatures are Ed25519 detached signatures written next to each file as
`<file>.sig`, produced by `omega-auto-services update sign <file>
<private-key-file>` (see `internal/updater/sign.go` and
`internal/autosvc/updatecmd.go`).

### First release only: generate the keypair

```
omega-auto-services update keygen > $HOME/.omega/release-keypair.txt
chmod 600 $HOME/.omega/release-keypair.txt
```

The file contains:

```
public_key:  <base64>   # pinned in settings after the release (Phase 7)
private_key: <base64>   # stays on the build host; never commit it
```

Extract the halves into files you will reuse for every release:

```
PUBLIC_KEY=$(sed -n 's/^public_key: //p' $HOME/.omega/release-keypair.txt)
PRIVATE_KEY=$(sed -n 's/^private_key: //p' $HOME/.omega/release-keypair.txt)

printf '%s' "$PRIVATE_KEY" > $HOME/.omega/release-signing-key
printf '%s' "$PUBLIC_KEY" > $HOME/.omega/release-public-key
chmod 600 $HOME/.omega/release-signing-key $HOME/.omega/release-public-key
```

> Generate the keypair exactly once. Rotating the key invalidates the pinned
> `update.public_key` on every host until it is reset, and old releases can no
> longer be verified.

### Sign every dist artifact

```
SIGN_KEY=$HOME/.omega/release-signing-key
cd dist/$VERSION
for f in omega_$VERSION_*.tar.gz omega_$VERSION_*.zip checksums.txt latest.json; do
  [ -f "$f" ] || continue
  omega-auto-services update sign "$f" "$SIGN_KEY"
done
cd ../..
```

This writes `<file>.sig` beside each archive, `checksums.txt`, and
`latest.json`. Every artifact an updater or downloader can fetch now has a
signature the pinned key can verify.

---

## Phase 4 — Build the OS packages (deb / rpm / homebrew)

```
make build VERSION=$VERSION
# `make build` produces bin/auto-services, bin/media-mcp, bin/api and
# bin/worker; `make packages` consumes the packager's staging names
# bin/omega-<name>@amd64, so stage them first:
cp bin/auto-services bin/omega-auto-services@amd64
cp bin/media-mcp bin/omega-media-mcp@amd64
# The Makefile passes omega-api=…@amd64 to the packager only when the host
# is NOT amd64 (`$(if $(filter amd64,$(GOARCH)),,…)`), so an arm64 release
# host also needs:
[ -f bin/api ] && cp bin/api bin/omega-api@amd64
make packages VERSION=$VERSION
```

`make packages` runs `cmd/packager` and writes to `dist/packages/`:

```
omega_1.4.1_amd64.deb
omega-1.4.1-1.x86_64.rpm      (only when rpmbuild is installed)
omega.rb                       (Homebrew formula)
packages.sha256
```

The systemd units from `deploy/systemd/*.service` and `*.timer` are embedded in
each deb/rpm.

Sign every package (and regenerate the package checksum list so it covers the
signatures too):

```
cd dist/packages
for f in *.deb *.rpm omega.rb packages.sha256; do
  [ -f "$f" ] || continue
  omega-auto-services update sign "$f" "$SIGN_KEY"
done
sha256sum * > packages.sha256
cd ../..
```

Arm64 packages: build the arm64 binaries first (`GOOS=linux GOARCH=arm64 go
build ... -o bin/<name>@arm64 ...`) and call the packager directly, since the
Makefile target only wires the amd64 paths:

```
go run ./cmd/packager --out dist/packages \
  omega-auto-services=bin/omega-auto-services@arm64 \
  omega-media-mcp=bin/omega-media-mcp@arm64 \
  omega-api=bin/omega-api@arm64 \
  omega-auto-services.service=deploy/systemd/omega-auto-services.service \
  omega-auto-services-sync.service=deploy/systemd/omega-auto-services-sync.service \
  omega-auto-services-sync.timer=deploy/systemd/omega-auto-services-sync.timer \
  omega-config-recovery.service=deploy/systemd/omega-config-recovery.service
```

---

## Phase 5 — Publish the file list

Create a human-readable file list of everything the release ships, with
sha256 digests, and keep it beside the artifacts:

```
cd dist/$VERSION
sha256sum omega_$VERSION_*.tar.gz omega_$VERSION_*.zip \
          checksums.txt latest.json files.txt 2>/dev/null > files.txt
cd ../..
omega-auto-services update sign dist/$VERSION/files.txt "$SIGN_KEY"
```

`files.txt` is uploaded as a release asset in Phase 6 so consumers can
enumerate exactly which files belong to the release.

---

## Phase 6 — Create the GitHub release

Run from `omega/` (paths are relative to the module, which is where the
artifacts live):

```
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega
gh release create "$TAG" \
  dist/$VERSION/omega_$VERSION_linux_amd64.tar.gz \
  dist/$VERSION/omega_$VERSION_linux_arm64.tar.gz \
  dist/$VERSION/omega_$VERSION_darwin_amd64.tar.gz \
  dist/$VERSION/omega_$VERSION_darwin_arm64.tar.gz \
  dist/$VERSION/omega_$VERSION_windows_amd64.zip \
  dist/$VERSION/omega_$VERSION_windows_arm64.zip \
  dist/$VERSION/checksums.txt \
  dist/$VERSION/latest.json \
  dist/$VERSION/files.txt \
  dist/$VERSION/*.sig \
  dist/packages/*.deb \
  dist/packages/*.rpm 2>/dev/null || true \
  dist/packages/omega.rb \
  dist/packages/packages.sha256 \
  dist/packages/*.sig \
  --title "$TAG" \
  --notes-file release-notes.md
```

`release-notes.md` is a file you write in `omega/` before this step (no
heredocs; write it with the editor). Then mark the release as "latest" if `gh`
did not already:

```
gh release edit "$TAG" --latest
```

What good looks like:

```
gh release view "$TAG" --json assets,isLatest
# shows every artifact above, each with its .sig alongside, isLatest: true
```

---

## Phase 7 — Pin update.public_key in settings

The public key produced in Phase 3 pins which release signatures the updater
trusts. Set it on the build host and on every host running the daemon:

```
PUBLIC_KEY=$(sed -n 's/^public_key: //p' $HOME/.omega/release-keypair.txt)
omega-auto-services config set update.public_key "$PUBLIC_KEY"
omega-auto-services config validate
```

`config set` validates before writing, so a malformed key never lands.
`update.public_key` lives in the `update` section of
`~/.config/omega/settings.json` (or `$OMEGA_SETTINGS_FILE`).

Then restart the daemon so the pin is in force:

```
systemctl restart omega-auto-services
systemctl show omega-auto-services.service -p ActiveState -p SubState
# expect: ActiveState=active SubState=running
```

On hosts without systemd, restart the `omega-auto-services` process however it
is supervised (launchd on macOS, Task Scheduler on Windows). The daemon reloads
settings live, but a restart guarantees the new key gates the very next update
check.

> With the key pinned, `require_checksum` (default true) plus the signature
> means an update is applied only when both the checksum and the Ed25519
> signature verify. With the key empty, checksum-only verification applies and
> the updater logs that the signature step is skipped.

---

## Post-release verification

Run these on a representative host after the release is live.

### 1. Verify signatures with `update verify`

`update verify` is offline: it checks `<file>.sig` against the pinned public
key (see `internal/updater/verify.go`).

```
PUBKEY=$HOME/.omega/release-public-key
cd /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/dist/$VERSION
for f in omega_$VERSION_*.tar.gz omega_$VERSION_*.zip \
         checksums.txt latest.json files.txt; do
  [ -f "$f" ] || continue
  omega-auto-services update verify "$f" "$PUBKEY" || exit 1
done
cd ../packages
for f in *.deb *.rpm omega.rb packages.sha256 files.txt 2>/dev/null; do
  [ -f "$f" ] || continue
  omega-auto-services update verify "$f" "$PUBKEY" || exit 1
done
```

Every command must print `signature verified` and exit 0. A tampered file or a
signature made with a different key fails here — that is the gate.

Sanity check that a wrong key is rejected:

```
omega-auto-services update verify dist/$VERSION/latest.json /etc/hosts
# expect: failure, exit non-zero
```

### 2. Confirm the updater sees the new version

```
omega-auto-services update status
omega-auto-services update check
# expect: available=true, remote=1.4.1, platform=linux-amd64 (or this host's)
```

### 3. Probe the bridge

The bridge serves its health endpoint at its configured bind/port
(`bridge.bind` / `bridge.port` in settings; default `127.0.0.1:8091`) and
answers `{"status":"ok","models":N}` (the `handleHealth` writer in
`internal/bridge/bridge.go`). The `api` binary is a different surface: it
listens on `:8080` (`SERVER_PORT`) and answers
`{"status":"healthy","service":"omega-production"}` — do not probe the two
against each other's expectations.

```
curl -sS http://127.0.0.1:8091/health
# expect: {"status":"ok","models":<count>}  (HTTP 200)
```

Override host/port with:

```
omega-auto-services config get bridge.bind
omega-auto-services config get bridge.port
```

### 4. Check the sync unit exits 0

The model-sync pass is `omega-auto-services-sync.service` (a oneshot running
`omega-auto-services once`; see `deploy/systemd/omega-auto-services-sync.service`):

```
systemctl start omega-auto-services-sync.service
systemctl show omega-auto-services-sync.service -p Result -p ActiveState -p SubState
# expect: Result=success  (SubState=dead for a finished oneshot)
```

Equivalent on any host without systemd:

```
/home/omega/.local/bin/omega-auto-services once
echo "sync exit=$?"
# expect: sync exit=0
```

Also confirm the daemon itself is healthy:

```
systemctl is-active omega-auto-services
# expect: active
```

### 5. End-to-end smoke (optional but recommended)

Install the new deb/rpm on a staging host, start the service, and repeat
steps 1–4 there. Confirm `/health` answers and the sync pass exits 0 before
rolling the release out to the fleet.

---

## Rollback

### Binary rollback on a host

`updater.Apply` snapshots the replaced binary to `<binary>.previous`
(`internal/updater/apply.go`). If the new release misbehaves:

```
systemctl stop omega-auto-services
cp -f /usr/bin/omega-auto-services.previous /usr/bin/omega-auto-services
# (use $HOME/.local/bin/omega-auto-services for user installs)
chmod 0755 /usr/bin/omega-auto-services
systemctl start omega-auto-services
systemctl show omega-auto-services.service -p ActiveState -p SubState
# expect: ActiveState=active
```

Then probe `/health` and run the sync pass again to confirm the previous
version is healthy.

### Release rollback on GitHub

If the release itself is bad (wrong artifacts, bad manifest):

```
gh release delete "$TAG" --yes          # or gh release edit "$TAG" --draft
git push --delete origin "$TAG"
```

Removing the release makes `latest.json` unavailable, so the updater's next
check fails safely and every host keeps running its current version
(checksum-only or signature verification refuses nothing; there is simply
nothing new to apply). To re-publish an earlier version as the current release,
build and ship its dist again under a new tag rather than reusing a deleted
tag.

### If the pinned key is wrong

```
omega-auto-services config unset update.public_key
omega-auto-services config validate
systemctl restart omega-auto-services
```

This reverts updates to checksum-only verification until the correct public key
is set.

---

## Release checklist

- [ ] Working tree clean on `master` (`git status --short` empty)
- [ ] Tag `v$VERSION` created, annotated, and pushed to origin
- [ ] `make dist VERSION=$VERSION` completed; `dist/$VERSION/` holds all six
      archives plus `checksums.txt` and `latest.json`
- [ ] `latest.json` reports `"version": "$VERSION"`
- [ ] Signing keypair generated (first release) or reused;
      `$HOME/.omega/release-signing-key` mode `0600`
- [ ] Every dist artifact signed (`<file>.sig` exists for each archive,
      `checksums.txt`, `latest.json`)
- [ ] `make packages VERSION=$VERSION` completed; deb/rpm/omega.rb exist in
      `dist/packages/`
- [ ] Every package signed; `packages.sha256` regenerated after signing
- [ ] `files.txt` written and signed
- [ ] GitHub release `v$VERSION` created with all assets and `.sig` files,
      marked latest, release notes published
- [ ] `update.public_key` set in settings on build host and fleet hosts;
      `config validate` passes; daemon restarted
- [ ] Signatures verified with `update verify` for every uploaded artifact
- [ ] `update check` reports the new version; `update status` shows the pin
- [ ] Bridge `/health` returns 200 `{"status":"healthy"}`
- [ ] `omega-auto-services-sync.service` (or `omega-auto-services once`)
      exits 0 / `Result=success`
- [ ] Staging host smoke test passed (optional)
- [ ] Rollback path confirmed: `<binary>.previous` restore procedure works
