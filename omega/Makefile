GO          ?= go
GOFUMPT     ?= gofumpt
VERSION     ?= $(shell git describe --tags --always --dirty 2>/dev/null || echo devel)
COMMIT      ?= $(shell git rev-parse --short HEAD 2>/dev/null || echo unknown)
BUILD_DATE  ?= $(shell date -u +%Y-%m-%dT%H:%M:%SZ)
LDFLAGS     = -s -w -X omega/internal/version.Version=$(VERSION) -X omega/internal/version.Commit=$(COMMIT) -X omega/internal/version.BuildDate=$(BUILD_DATE)
BUILDDIR    ?= bin
BINS        = media-mcp api worker auto-services

# MKINSTALL stages the daemon binary beside its final path the way the install
# target does, so a deploy can rename it into place atomically without
# rewriting the install recipe.
define MKINSTALL
$(MKDIR) "$(INSTALL_DIR)"
$(CP) $(BUILDDIR)/auto-services "$(INSTALL_DIR)/.omega-auto-services.new"
$(CHMOD) 0755 "$(INSTALL_DIR)/.omega-auto-services.new"
endef

# Installation layout. PREFIX follows the usual convention, DESTDIR is the
# packaging staging directory and BINDIR the directory the binaries land in.
PREFIX      ?= $(HOME)/.local
BINDIR      ?= $(PREFIX)/bin
DESTDIR     ?=
INSTALL_DIR := $(DESTDIR)$(BINDIR)

# The file primitives are plain POSIX tools (available on Linux, macOS and in
# the Git Bash shell on Windows); they are variables so a platform without
# them can be pointed at an alternative.
MKDIR       ?= mkdir -p
CP          ?= cp
MV          ?= mv -f
CHMOD       ?= chmod
RM          ?= rm -f
RMRF        ?= rm -rf
TAR         ?= tar

FORCE:

.PHONY: FORCE all fmt gofumpt gofumpt-check gofumpt-install vet test build clean install \
        deploy uninstall audit crossbuild dist zip-file $(BINS:%=$(BUILDDIR)/%)

all: fmt vet test build

fmt:
	$(GO) fmt ./...

# gofumpt is the stricter formatter CI and the pre-commit hooks enforce.
# Install it with: go install mvdan.cc/gofumpt@latest

gofumpt:
	@files="$$($(GOFUMPT) -l . || true)"; \
	if [ -n "$$files" ]; then $(GOFUMPT) -w $$files; fi

gofumpt-check:
	@files="$$($(GOFUMPT) -l . || true)"; \
	if [ -n "$$files" ]; then \
	  echo "$$files"; \
	  $(GOFUMPT) -d $$files; \
	  echo "gofumpt: the files above are not formatted (run: make gofumpt)"; \
	  exit 1; \
	fi

gofumpt-install:
	$(GO) install mvdan.cc/gofumpt@latest

vet:
	$(GO) vet ./...

test:
	$(GO) test -race -count=1 ./...

build: $(BINS:%=$(BUILDDIR)/%)

$(BUILDDIR):
	$(MKDIR) $(BUILDDIR)

$(BUILDDIR)/media-mcp: $(BUILDDIR)
	$(GO) build -trimpath -ldflags="$(LDFLAGS)" -o $@ ./cmd/media-mcp

$(BUILDDIR)/api: $(BUILDDIR)
	$(GO) build -trimpath -ldflags="$(LDFLAGS)" -o $@ ./cmd/api

$(BUILDDIR)/worker: $(BUILDDIR)
	$(GO) build -trimpath -ldflags="$(LDFLAGS)" -o $@ ./cmd/worker

$(BUILDDIR)/auto-services: $(BUILDDIR)
	$(GO) build -trimpath -ldflags="$(LDFLAGS)" -o $@ ./cmd/auto-services

# The install target only uses portable tools (mkdir, cp, chmod), so it works
# the same on Linux, macOS and Windows (Git Bash / MSYS).
# Install by rename, not by copy: a running process cannot have its executable
# opened for writing (ETXTBSY), and the daemon an operator is installing over
# is exactly such a process — as is any agent session that launched the bridge
# MCP from it. Writing a sibling temp file and renaming it over the target
# replaces the binary on disk while everything running keeps its own inode, so
# an install never has to stop the service it is upgrading.
install: build
	$(MKDIR) "$(INSTALL_DIR)"
	$(CP) $(BUILDDIR)/media-mcp "$(INSTALL_DIR)/.omega-media-mcp.new"
	$(CP) $(BUILDDIR)/api "$(INSTALL_DIR)/.omega-api.new"
	$(CP) $(BUILDDIR)/worker "$(INSTALL_DIR)/.omega-worker.new"
	$(CP) $(BUILDDIR)/auto-services "$(INSTALL_DIR)/.omega-auto-services.new"
	$(CHMOD) 0755 \
	  "$(INSTALL_DIR)/.omega-media-mcp.new" \
	  "$(INSTALL_DIR)/.omega-api.new" \
	  "$(INSTALL_DIR)/.omega-worker.new" \
	  "$(INSTALL_DIR)/.omega-auto-services.new"
	$(MV) -f "$(INSTALL_DIR)/.omega-media-mcp.new" "$(INSTALL_DIR)/omega-media-mcp"
	$(MV) -f "$(INSTALL_DIR)/.omega-api.new" "$(INSTALL_DIR)/omega-api"
	$(MV) -f "$(INSTALL_DIR)/.omega-worker.new" "$(INSTALL_DIR)/omega-worker"
	$(MV) -f "$(INSTALL_DIR)/.omega-auto-services.new" "$(INSTALL_DIR)/omega-auto-services"
	@echo "installed into $(INSTALL_DIR)"

# deploy swaps the daemon binary under the service's feet and restarts it in
# one command. The new binary is staged beside its final path and renamed
# atomically, the unit restarts once, and readiness is polled once a second so
# the command returns within a second of the bridge answering. The bridge now
# binds before it builds its catalog, so this window is the process's own
# lifetime. Earlier the loop polled with no pause at all, which a connection the
# bridge refuses answers instantly: twenty probes burned their budget in
# milliseconds and every successful deploy still reported failure.
BRIDGE_PORT ?= 8091
deploy: build
	@set -e; \
	$(MKINSTALL); \
	$(MV) -f "$(INSTALL_DIR)/.omega-auto-services.new" "$(INSTALL_DIR)/omega-auto-services"; \
	systemctl restart omega-auto-services.service; \
	for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do \
	  if curl -fsS --max-time 2 -o /dev/null http://127.0.0.1:$(BRIDGE_PORT)/healthz 2>/dev/null; then \
	    echo "bridge ready after $$i seconds"; exit 0; \
	  fi; \
	  sleep 1; \
	done; \
	echo "bridge did not answer within the poll budget"; exit 1

uninstall:
	$(RM) \
	  "$(INSTALL_DIR)/omega-media-mcp" \
	  "$(INSTALL_DIR)/omega-api" \
	  "$(INSTALL_DIR)/omega-worker" \
	  "$(INSTALL_DIR)/omega-auto-services"

clean:
	$(RMRF) $(BUILDDIR)


# crossbuild proves the daemon is portable: every binary compiles for Linux,
# macOS and Windows (amd64/arm64) with CGO disabled. Keep the SQLite driver
# pure Go (modernc.org/sqlite) or this target breaks.
crossbuild:
	@for os in linux darwin windows; do \
	  for arch in amd64 arm64; do \
	    GOOS=$$os GOARCH=$$arch CGO_ENABLED=0 $(GO) build ./... || exit 1; \
	    echo "cross build $$os/$$arch ok"; \
	  done; \
	done
	GOOS=windows CGO_ENABLED=0 $(GO) vet ./...
	GOOS=darwin CGO_ENABLED=0 $(GO) vet ./...

# dist builds signed-by-checksum release archives for every supported
# platform (linux/darwin/windows x amd64/arm64), plus latest.json for the
# self-updater. Output: dist/<version>/
# The Windows setup is one clickable executable with all four binaries embedded
# (omega/internal/setup embeds bin/windows). A release therefore ships a single
# file the operator double-clicks; a development build embeds nothing and the
# setup falls back to the binaries next to it.
SETUP_ENTRY := omega-setup.exe
WINSTAGE := bin/windows

$(WINSTAGE)/omega-%.exe: $(BUILDDIR)/% FORCE
	@mkdir -p $(WINSTAGE)
	GOOS=windows GOARCH=amd64 CGO_ENABLED=0 $(GO) build -trimpath \
	  -ldflags="-s -w -X omega/internal/version.Version=$(VERSION) -X omega/internal/version.Commit=$(COMMIT) -X omega/internal/version.BuildDate=$(BUILD_DATE)" \
	  -o $@ ./cmd/$*

$(SETUP_ENTRY): $(WINSTAGE)/omega-auto-services.exe $(WINSTAGE)/omega-media-mcp.exe $(WINSTAGE)/omega-api.exe $(WINSTAGE)/omega-worker.exe
	$(RMRF) internal/setup/assets/*
	for bin in $(DIST_BINS); do cp "$(WINSTAGE)/omega-$$bin.exe" "internal/setup/assets/" || exit 1; done; 
	GOOS=windows GOARCH=amd64 CGO_ENABLED=0 $(GO) build -trimpath \
	  -ldflags="-s -w -X omega/internal/version.Version=$(VERSION) -X omega/internal/version.Commit=$(COMMIT) -X omega/internal/version.BuildDate=$(BUILD_DATE)" \
	  -o $(SETUP_ENTRY) ./cmd/setup || exit 1
	$(RMRF) internal/setup/assets/*
	echo "Omega setup binary: $(SETUP_ENTRY)"

setup: $(SETUP_ENTRY)

# dist builds every binary for every supported platform, wraps each platform's
# set (binaries + LICENSE + README + the deploy units) in one archive, and
# publishes a checksums.txt so an installation can verify what it downloaded.
# The updater's manifest still names the daemon archive per platform.
DIST      ?= dist
PKGDIR    ?= dist/packages
DIST_BINS := media-mcp api worker auto-services
DIST_EXTRAS := README.md ../LICENSE

dist:
	$(RMRF) dist
	@version="$(VERSION)"; commit="$(COMMIT)"; date="$(BUILD_DATE)"; \
	for os in linux darwin windows; do \
	  for arch in amd64 arm64; do \
	    out="dist/$$version"; mkdir -p "$$out"; \
	    stage="dist/$$version/stage-$$os-$$arch"; mkdir -p "$$stage"; \
	    for bin in $(DIST_BINS); do \
	      name="omega-$$bin"; \
	      GOOS=$$os GOARCH=$$arch CGO_ENABLED=0 $(GO) build -trimpath \
	        -ldflags="-s -w -X omega/internal/version.Version=$$version -X omega/internal/version.Commit=$$commit -X omega/internal/version.BuildDate=$$date" \
	        -o "$$stage/$$name" ./cmd/$$bin || exit 1; \
	      if [ "$$os" = "windows" ]; then mv "$$stage/$$name" "$$stage/$$name.exe"; fi; \
	    done; \
	    if [ "$$os" = "windows" ]; then \
	      cp "$$stage/omega-auto-services.exe" "$$stage/$(SETUP_ENTRY)" || exit 1; \
	    fi; \
	    for extra in $(DIST_EXTRAS); do \
	      if [ -f "$$extra" ]; then cp "$$extra" "$$stage/"; fi; \
	    done; \
	    if [ -d deploy ]; then cp -r deploy "$$stage/deploy"; fi; \
	    archive="omega_$${version}_$${os}_$${arch}"; \
	    if [ "$$os" = "windows" ]; then \
	      ( cd "$$stage" && python3 -m zipfile -c "../$$archive.zip" ./* ) || exit 1; \
	    else \
	      ( cd "$$stage" && $(TAR) -czf "../$$archive.tar.gz" ./* ) || exit 1; \
	    fi; \
	    $(RM) -r "$$stage"; \
	  done; \
	done; \
	( cd "dist/$$version" && sha256sum ./*.tar.gz ./*.zip > checksums.txt 2>/dev/null || true ); \
	$(GO) run ./cmd/release-manifest -dir dist/$(VERSION) -version $(VERSION)
	@echo "release artifacts:"; ls -1 dist/$(VERSION)

zip-file:
	@set -e; \
	if command -v zip >/dev/null 2>&1; then \
	  zip -q "$(ARCHIVE)" "$(FILE)"; \
	elif command -v python3 >/dev/null 2>&1; then \
	  python3 -m zipfile -c "$(ARCHIVE)" "$(FILE)"; \
	elif command -v python >/dev/null 2>&1; then \
	  python -m zipfile -c "$(ARCHIVE)" "$(FILE)"; \
	else \
	  echo "no zip tool found: install zip or python" >&2; \
	  exit 1; \
	fi

audit:
	$(GO) vet ./...
	@command -v govulncheck >/dev/null 2>&1 && govulncheck ./... || echo "govulncheck not installed; run: go install golang.org/x/vuln/cmd/govulncheck@latest"
	$(GO) mod verify

# packages builds the OS packages from the binaries the dist target already
# produced: a .deb per architecture, an .rpm where rpmbuild is installed, a
# Homebrew formula, and a checksum manifest. `make packages VERSION=v1.3.4`.
packages: build
	@version="$(VERSION)"; \
	rm -rf $(PKGDIR); mkdir -p $(PKGDIR); \
	units=""; \
	for unit in deploy/systemd/*.service deploy/systemd/*.timer; do \
	  [ -f "$$unit" ] || continue; \
	  units="$$units $$(basename $$unit)=$$(pwd)/$$unit"; \
	done; \
	$(GO) run ./cmd/packager --out $(PKGDIR) \
	  omega-auto-services=$(BUILDDIR)/omega-auto-services@amd64 \
	  omega-media-mcp=$(BUILDDIR)/omega-media-mcp@amd64 \
	  $(if $(filter amd64,$(GOARCH)),,omega-api=$(BUILDDIR)/omega-api@amd64) \
	  $$units
	@echo "packages:"; ls -1 $(PKGDIR)
