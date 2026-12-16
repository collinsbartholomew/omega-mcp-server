# Packaging Contract: Release Engineering Requirements

## Overview

This document defines the release engineering requirements for the Omega Agentic Studio Rust port. All artifacts must be cryptographically verifiable, atomically updatable, and consistently named.

## Artifact Naming Convention

All release archives follow the pattern:

```
omega_<version>_<os>_<arch>.<ext>
```

Where:
- `<version>` is the semantic version (e.g., `1.2.3`)
- `<os>` is `linux`, `darwin`, or `windows`
- `<arch>` is `amd64` or `arm64`
- `<ext>` is `tar.gz` or `zip`

## Checksum Sidecars

Every artifact must have a `.sha256` sidecar file containing:

```
<sha256-hash>  <filename>
```

Format: lowercase hex SHA-256, two spaces, filename, newline.

## Ed25519 Detached Signatures

Every artifact must have a `.sig` file containing:

```
omega release signature v1
key: <base64(key_id)>
sig: <base64(signature)>
```

The key_id is the first 8 bytes of SHA-256(public_key).

## .deb Package Format

### Structure

A `.deb` is an ar archive containing:
1. `debian-binary` - version `2.0\n`
2. `control.tar.gz` - metadata and maintainer scripts
3. `data.tar.gz` - filesystem contents

### Control Archive Contents

`control.tar.gz` contains:
- `./control` (0644) - package metadata
- `./postinst` (0755) - install script
- `./prerm` (0755) - removal script

### Data Archive Layout

`data.tar.gz` contains:
- `usr/bin/<binary>` (0755) - executables
- `lib/systemd/system/*.service` (0644) - systemd units
- `lib/systemd/system/*.timer` (0644) - timer units

### Maintainer Scripts

**postinst** (run after install, before package unpacking complete):
```sh
#!/bin/sh
set -e
systemctl daemon-reload
systemctl enable --now <service>.service
systemctl enable --now <service>-sync.timer
```

**prerm** (run before removal):
```sh
#!/bin/sh
set -e
systemctl disable --now <service>-sync.timer || true
systemctl disable --now <service>-config-recovery.service || true
systemctl disable --now <service>.service || true
```

## .rpm Package Format

A spec file must be generated with:
- `%description` - package description
- `%install` - file installation (binaries to `/usr/bin`, units to `/lib/systemd/system`)
- `%files` - file list
- `%post` - service enablement
- `%preun` - service disablement

### Build Process

If `rpmbuild` is not available, the build must:
- Print a clear message: "rpmbuild not found, skipping RPM build"
- Exit with non-zero status code distinction (use specific error type)

## Homebrew Formula

The formula class must:

```ruby
class Omega < Formula
  desc "The local bridge every AI coding client points at"
  homepage "https://github.com/collinsbartholomew/omega-agent-studio"
  version "<version>"
  url "<archive-url>"
  sha256 "<sha256>"

  def install
    bin.install "omega-auto-services" => "omega-auto-services"
    bin.install "omega-media-mcp" => "omega-media-mcp"
    # ... all binaries the port ships
  end

  def post_install
    # Install the user service: this is the only launchd scope that works
    # unprivileged. The system scope requires root to install into
    # /Library/LaunchDaemons, while the user scope installs into
    # ~/Library/LaunchAgents and works without elevation.
    (HOMEBREW_PREFIX/"libexec").mkpath
    (var/"log/omega").mkpath
    system bin/"omega-auto-services", "install", "--user"
  end
end
```

## Atomic Self-Update Procedure

1. **Download** to a temp file (pattern: `.omega-update-download-<pid>-<seq>-<nanos>`)
2. **Verify size** matches manifest Content-Length
3. **Verify checksum** against manifest SHA-256 (fail if missing when required)
4. **Verify signature** against pinned public key (if configured)
5. **Extract binary** from archive (tar.gz or zip)
6. **Snapshot** running image to `<target>.previous`
7. **Atomic rename** temp file to target
8. **Restore snapshot** on any failure

### Settings Preservation

User settings must survive updates:
- Old `settings.json` is read
- New defaults are applied only for unset keys
- No user-provided value is overwritten

## Verification Before Apply

The updater's `Apply` function must enforce:
1. HTTPS requirement for all URLs (except loopback for testing)
2. Checksum verification (required when `require_checksum=true`)
3. Signature verification (when public key is pinned)
4. Size verification (if manifest provides size)

### Public Key Pinning

The public key must be:
- Read from config at `omega.updater.key`
- Stored as raw 32 bytes or base64-encoded text
- Never trimmed as raw bytes (trailing `0x0A` is significant)

## Build Command

Build packages with:
```bash
omega-packager --out dist/packages \
  --maintainer "Omega <noreply@example.com>" \
  --version <version> \
  omega-auto-services=<path>@amd64 \
  omega-media-mcp=<path>@amd64 \
  omega-auto-services.service=<service-path> \
  omega-auto-services.timer=<timer-path> \
  omega-config-recovery.service=<config-recovery-service-path>
```

## Tests

All tests must be hermetic:
- No network access
- No absolute paths (except temp dirs and system paths)
- Temp dirs only via `tempfile` or `std::env::temp_dir()`