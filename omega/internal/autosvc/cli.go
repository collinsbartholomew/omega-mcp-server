package autosvc

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"syscall"
	"time"

	"omega/internal/circuit"
	"omega/internal/feed"
	"omega/internal/health"
	"omega/internal/logging"
	"omega/internal/metrics"
	"omega/internal/middleware"
	"omega/internal/settings"
	"omega/internal/version"
)

// Main is the CLI entry point for the auto-services command.
// Returns the process exit code.
func Main(args []string) int {
	logWrapper := logging.NewDefaultLogger()
	logger := logWrapper.Logger

	if len(args) < 2 {
		usage()
		return 2
	}

	if args[1] == "config" {
		return runConfigCommand(args[2:], logger)
	}
	if args[1] == "version" {
		fmt.Printf("%s %s\n", version.String(), version.Platform())
		return 0
	}
	if args[1] == "install" || args[1] == "uninstall" {
		return runInstallerCommand(args[1], args[2:], logger)
	}
	// register takes credentials for any number of providers and lets the tool
	// do the rest: keys are stored, accounts discovered, every client config
	// rewritten.
	if args[1] == "register" {
		return runRegisterCommand(args[2:], logger)
	}
	// recover reverts every managed client config to its backup and turns the
	// MCP off, which is what a force-killed daemon leaves behind: client
	// configs pointing at a bridge that is no longer running.
	if args[1] == "recover" {
		return runRecoverCommand(args[2:], logger)
	}
	// agents lists the permanent roster of named agents and runs one turn
	// through a chosen agent.
	if args[1] == "agents" {
		return runAgentsCommand(args[2:], logger)
	}
	// env refresh re-exports every managed credential for the current user.
	if args[1] == "env" && len(args) > 2 && args[2] == "refresh" {
		return runEnvRefreshCommand(logger)
	}
	// token prints one credential for the config writers (Codex auth.command).
	// It writes to stdout only, so a client can capture it directly.
	if args[1] == tokenCommandName {
		return runTokenCommand(args[2:])
	}

	command := args[1]
	switch command {
	case "run", "once", "status", "feed", "write-rc", "write-crushrc", "write-zed", "write-codex", "write-hermes", "write-antigravity", "write-goose", "write-deepai", "write-claude", "project", "media-fix", "update", "bridge":
		cfg, err := DefaultConfig()
		if err != nil {
			logger.Error("configuration error", "error", err)
			return 2
		}
		if err := cfg.Validate(); err != nil {
			logger.Error("configuration validation failed", "error", err)
			return 2
		}
		logger, logCloser := buildLogger(cfg, logger)
		for _, warning := range cfg.Warnings {
			logger.Warn("provider discovery", "warning", warning)
		}
		defer func() {
			if logCloser != nil {
				logCloser.Close()
			}
		}()
		if command == "status" {
			if err := printStatus(cfg.StatusFile, os.Stdout); err != nil {
				fmt.Fprintln(os.Stderr, err)
				return 1
			}
			return 0
		}
		if command == "feed" {
			if err := runFeed(cfg, logger); err != nil {
				logger.Error("model feed server stopped", "error", err)
				return 1
			}
			return 0
		}
		if command == "media-fix" {
			if err := withLock(cfg, func() error {
				service, err := NewService(cfg, logger)
				if err != nil {
					return err
				}
				fixed, err := service.RunMediaFix(context.Background(), cfg.MediaFix)
				if err != nil {
					return err
				}
				logger.Info("media-fix complete", "sessions_fixed", fixed)
				return nil
			}); err != nil {
				logger.Error("media-fix failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-rc" {
			if err := withLock(cfg, func() error {
				service, err := NewService(cfg, logger)
				if err != nil {
					return err
				}
				return service.WriteAllowlists()
			}); err != nil {
				logger.Error("write-rc failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-crushrc" {
			if err := withLock(cfg, func() error { return WriteCrushrc(cfg, logger) }); err != nil {
				logger.Error("write-crushrc failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-zed" {
			if err := withLock(cfg, func() error { return WriteZedSettings(cfg, logger) }); err != nil {
				logger.Error("write-zed failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-codex" {
			if err := withLock(cfg, func() error { return WriteCodexConfig(cfg, logger) }); err != nil {
				logger.Error("write-codex failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-hermes" {
			if err := withLock(cfg, func() error { return WriteHermesConfig(cfg, logger) }); err != nil {
				logger.Error("write-hermes failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-antigravity" {
			if err := withLock(cfg, func() error { return WriteAntigravityConfig(cfg, logger) }); err != nil {
				logger.Error("write-antigravity failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-goose" {
			if err := withLock(cfg, func() error { return WriteGooseConfig(cfg, logger) }); err != nil {
				logger.Error("write-goose failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-deepai" {
			if err := withLock(cfg, func() error { return WriteDeepAICodeConfig(cfg, logger) }); err != nil {
				logger.Error("write-deepai failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "write-claude" {
			if err := withLock(cfg, func() error { return WriteClaudeConfig(cfg, logger) }); err != nil {
				logger.Error("write-claude failed", "error", err)
				return 1
			}
			return 0
		}
		if command == "project" {
			return runProjectCommand(args[2:], cfg, logger)
		}
		if command == "update" {
			return runUpdateCommand(args[2:], cfg, logger)
		}
		if command == "bridge" {
			return runBridgeCommand(args[2:], cfg, logger)
		}
		if err := runCommand(command, cfg, logger); err != nil {
			logger.Error("service stopped", "error", err)
			return 1
		}
		return 0
	case "help", "-h", "--help":
		usage()
		return 0
	default:
		usage()
		return 2
	}
}

func usage() {
	fmt.Fprintln(os.Stderr, "usage: omega-auto-services <run|once|status|feed|write-rc|write-crushrc|write-zed|write-codex|write-hermes|write-antigravity|write-goose|write-deepai|env|token|recover|agents|project|config|bridge|media-fix|update|install|uninstall|version>")
	fmt.Fprintln(os.Stderr, "  run          refresh model allowlists continuously (includes media-fix)")
	fmt.Fprintln(os.Stderr, "  once         refresh once and exit")
	fmt.Fprintln(os.Stderr, "  status       print the last cycle status")
	fmt.Fprintln(os.Stderr, "  feed         start the model feed HTTP server for Omega Production MCP integration")
	fmt.Fprintln(os.Stderr, "  write-rc     regenerate Crush allowlists from current state (no API calls)")
	fmt.Fprintln(os.Stderr, "  write-crushrc regenerate the managed Crush provider block (no API calls)")
	fmt.Fprintln(os.Stderr, "  write-zed    populate Zed settings.json from the Crush allowlists (no API calls)")
	fmt.Fprintln(os.Stderr, "  write-codex  populate Codex config.toml providers (no API calls)")
	fmt.Fprintln(os.Stderr, "  write-hermes populate Hermes config.yaml providers + .env credentials")
	fmt.Fprintln(os.Stderr, "  write-antigravity register the Omega MCP in Antigravity mcp_config.json")
	fmt.Fprintln(os.Stderr, "  write-goose  write goose custom_providers JSON files (no API calls)")
	fmt.Fprintln(os.Stderr, "  write-deepai  refresh the deepai-code pi agent config (models.json + auth.json, no API calls)")
	fmt.Fprintln(os.Stderr, "  env          manage environment credentials")
	fmt.Fprintln(os.Stderr, "    refresh    re-export every managed credential for the current user")
	fmt.Fprintln(os.Stderr, "  token        print one credential for the config writers (Codex auth.command)")
	fmt.Fprintln(os.Stderr, "  recover      revert every managed client config to its backup and turn the MCP off")
	fmt.Fprintln(os.Stderr, "  agents       list the permanent roster of named agents and run one turn through a chosen agent")
	fmt.Fprintln(os.Stderr, "  project      inspect or edit per-project configuration")
	fmt.Fprintln(os.Stderr, "  config       inspect or edit the settings file (init, show, get, set, unset, validate)")
	fmt.Fprintln(os.Stderr, "  bridge       run the OpenAI/Gemini-compatible provider bridge or its MCP server")
	fmt.Fprintln(os.Stderr, "  media-fix    strip base64 images from Crush session history to prevent 422 errors")
	fmt.Fprintln(os.Stderr, "  update       check, apply or describe self-updates")
	fmt.Fprintln(os.Stderr, "  install      install the daemon as a privileged system service (--dry-run to preview)")
	fmt.Fprintln(os.Stderr, "  uninstall    remove the installed service")
	fmt.Fprintln(os.Stderr, "  version      print the build version and platform")
}

func runFeed(cfg Config, logger *slog.Logger) error {
	// The feed server hands provider keys to its callers, so it never starts
	// without a credential of its own: an unauthenticated feed on a non-loopback
	// bind is an open key dispenser. `--force` existed implicitly before; the
	// explicit door is bridge.allow_anonymous for loopback, not this.
	if strings.TrimSpace(cfg.ModelFeed.AuthToken) == "" {
		return errors.New("model feed auth token is not set; configure feed.auth_token in the settings file (or OMEGA_MODEL_FEED_AUTH_TOKEN) before starting the feed server")
	}
	if !cfg.ModelFeed.Enabled {
		logger.Warn("feed.enabled is false; starting anyway because the feed subcommand was requested")
	}
	// Create key pool from configured providers. Key-file providers (Token
	// Harbor accounts, nvidia5) carry no inline key, so resolve them the same
	// way a probe does instead of handing the pool an empty string.
	keyConfigs := make([]feed.KeyConfig, 0, len(cfg.Providers))
	for _, p := range cfg.Providers {
		key, err := loadProviderKey(p, logger)
		if err != nil {
			logger.Warn("provider has no usable key; leaving it out of the feed key pool", "provider", p.ID, "error", err)
			continue
		}
		keyConfigs = append(keyConfigs, feed.KeyConfig{
			ID:      p.ID,
			Key:     key,
			BaseURL: p.BaseURL,
		})
	}

	keyPool := feed.NewKeyPool(logger, keyConfigs)
	keyPool.SetCooldownDuration(cfg.KeyPool.CooldownDuration)
	keyPool.SetMaxFailures(cfg.KeyPool.MaxFailures)

	// Create reverse proxy
	proxy := feed.NewReverseProxy(keyPool, logger, cfg.BaseURL)

	// Create model feed server
	feedServer := feed.NewModelFeedServer(keyPool, proxy, logger, cfg.ModelFeed.BaseURL, cfg.ModelFeed.Port, cfg.ModelFeed.AuthToken)

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	// Set up health checks
	healthRegistry := health.NewRegistry(logger)
	healthRegistry.Register("key_pool", func(ctx context.Context) health.Dependency {
		healthy := keyPool.GetHealthyCount()
		total := keyPool.GetTotalCount()
		if healthy == 0 {
			return health.Dependency{Name: "key_pool", Status: health.StatusUnhealthy, Error: "no healthy keys"}
		}
		if healthy < total {
			return health.Dependency{Name: "key_pool", Status: health.StatusDegraded, Error: fmt.Sprintf("%d of %d keys healthy", healthy, total)}
		}
		return health.Dependency{Name: "key_pool", Status: health.StatusHealthy}
	})

	// Build HTTP handler with middleware
	mux := http.NewServeMux()
	feedServer.RegisterRoutes(mux)

	// Add health and metrics endpoints
	mux.HandleFunc("/health", healthRegistry.Handler())
	mux.HandleFunc("/metrics", metrics.Global.PrometheusHandler())

	// Wrap with middleware chain
	handler := middleware.RequestIDMiddleware(mux)
	handler = middleware.LoggerMiddleware(logger, handler)
	handler = middleware.TimeoutMiddleware(30*time.Second, handler)

	// CORS - explicit origins from config, no wildcard with credentials
	corsOrigins := cfg.ModelFeed.CORSOrigins
	if len(corsOrigins) == 0 {
		corsOrigins = []string{"http://localhost:3000", "http://localhost:8080"}
	}
	handler = middleware.NewCORSMiddleware(corsOrigins, false,
		[]string{"GET", "POST", "OPTIONS"},
		[]string{"Authorization", "Content-Type", "X-Request-ID"},
		[]string{"X-Request-ID"},
		false, 60,
	).Handler(handler)

	// Rate limiting
	rateLimitRPS, rateLimitBurst := cfg.ModelFeed.RateLimitRPS, cfg.ModelFeed.RateLimitBurst
	if rateLimitRPS < 1 {
		rateLimitRPS = 100
	}
	if rateLimitBurst < 1 {
		rateLimitBurst = 200
	}
	rateLimiter := middleware.NewRateLimiter(rateLimitRPS, rateLimitBurst, 5*time.Minute)
	handler = rateLimiter.Middleware(handler)

	server := &http.Server{
		Addr:              fmt.Sprintf(":%d", cfg.ModelFeed.Port),
		Handler:           handler,
		ReadTimeout:       cfg.ModelFeed.ReadTimeout,
		WriteTimeout:      cfg.ModelFeed.WriteTimeout,
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
		MaxHeaderBytes:    1 << 20,
	}

	// Start server in goroutine
	serverErr := make(chan error, 1)
	go func() {
		logger.Info("model feed server starting", "port", cfg.ModelFeed.Port)
		if err := server.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			serverErr <- err
		}
	}()

	// Wait for shutdown signal or server error
	select {
	case <-ctx.Done():
		logger.Info("shutdown signal received")
	case err := <-serverErr:
		logger.Error("server error", "error", err)
		stop()
	}

	// Graceful shutdown
	shutdownCtx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()

	// Release all agents
	agentIDs := feedServer.GetAgentIDs()
	for _, agentID := range agentIDs {
		feedServer.ReleaseAgent(agentID)
	}

	if err := server.Shutdown(shutdownCtx); err != nil {
		logger.Error("server shutdown error", "error", err)
	}

	logger.Info("model feed server stopped")
	return nil
}

func runCommand(mode string, cfg Config, logger *slog.Logger) error {
	service, err := NewService(cfg, logger)
	if err != nil {
		return err
	}

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	// A restart is one stop plus one start, so the port is unavailable for
	// the process's own lifetime and nothing more. The bridge therefore
	// binds before the lock and the slower startup work - writing eight
	// client configs, scanning the project roots - which then happens while
	// the listener is already accepting. An agent whose traffic comes
	// through this daemon waits out the process start instead of a
	// connection refused, and a daemon that restarts while the periodic
	// sync holds the lock serves that whole wait instead of crash-looping
	// the unit every five seconds. A second daemon still fails fast: the
	// bridge's port is the guard, because the first daemon holds it.
	var stopBridge func()
	if mode == "run" {
		stopBridge = startBridge(ctx, cfg, logger)
		defer func() { stopBridge() }()
	}

	// The lock waits on either path. A probe cycle holds it for as long as
	// probing takes (media probes are slow by design), so both the periodic
	// sync and a restarting daemon queue behind it rather than being turned
	// away; only a genuinely stuck holder outlives the wait.
	lock, err := acquireLockWait(cfg.LockFile, 5*time.Minute)
	if err != nil {
		return fmt.Errorf("acquire lock: %w", err)
	}
	defer func() { lock.Unlock() }()

	writeClientConfigsErr := writeClientConfigs(cfg, logger)
	if writeClientConfigsErr != nil {
		if mode == "once" {
			return writeClientConfigsErr
		}
		logger.Error("client config write failed", "error", writeClientConfigsErr)
	}
	syncProjectConfigs(cfg, logger)

	if mode == "once" {
		if !cfg.ProbingEnabled {
			logger.Info("probing disabled; nothing to do")
			return nil
		}
		report := service.RunCycle(ctx)
		if err := ctx.Err(); err != nil {
			return fmt.Errorf("interrupted before completing the cycle")
		}
		if err := writeStatus(cfg, report, nil, service.now()); err != nil {
			logger.Error("could not write status", "error", err)
		}
		logReport(report, logger)
		if failures := providerFailures(report); failures > 0 {
			if !anyApplied(report) {
				return fmt.Errorf("no provider was updated (%d failed)", failures)
			}
			return fmt.Errorf("%d provider(s) failed", failures)
		}
		if !anyApplied(report) {
			logger.Info("no provider needed an update")
		}
		return nil
	}

	// Run mode yields the daemon lock while idle. The periodic sync pass is
	// the only prober (this daemon runs with probing off) and it takes the
	// same lock; a daemon that holds the lock for its whole lifetime locks
	// the sync out for good, so the allowlists stop being refreshed and every
	// client's model list goes stale. Each pass below reacquires the lock for
	// the duration of its own writes.
	if err := lock.Unlock(); err != nil {
		logger.Warn("could not release the daemon lock", "error", err)
	}

	logStartup(cfg, logger)

	currentCfg := cfg
	currentService := service
	// lastProviders detects a provider-set change so every client config is
	// rewritten, not only the ones a cycle happens to touch.
	lastProviders := providerSignature(currentCfg)

	refreshTicker := time.NewTicker(currentCfg.ModelListRefreshInterval)
	defer refreshTicker.Stop()
	cycleTimer := time.NewTimer(currentCfg.Interval)
	defer cycleTimer.Stop()
	mediaFixTicker := time.NewTicker(currentCfg.MediaFix.Interval)
	defer mediaFixTicker.Stop()

	limitTicker := time.NewTicker(limitIntervalOr(currentCfg))
	defer limitTicker.Stop()
	var limitC <-chan time.Time
	if limitsEnabled(currentCfg) {
		limitC = limitTicker.C
	}

	updateTicker := time.NewTicker(updateIntervalOr(currentCfg, 6*time.Hour))
	defer updateTicker.Stop()
	var updateC <-chan time.Time
	if updatesEnabled(currentCfg) {
		updateC = updateTicker.C
	}

	// With probing disabled the daemon only maintains the session media fix.
	// It must not touch anything Crush uses to connect: no model probes, no
	// model list refresh, and no allowlist rewrites. A nil channel never
	// fires, so those cases are simply never selected.
	gated := func(c Config) (<-chan time.Time, <-chan time.Time) {
		if c.ProbingEnabled {
			return refreshTicker.C, cycleTimer.C
		}
		return nil, nil
	}
	refreshC, cycleC := gated(currentCfg)
	if !currentCfg.ProbingEnabled {
		logger.Info("probing disabled; only the session media fix runs")
	}

	// Live reload: the watcher parses the settings file and hands a validated
	// Settings value to this loop. Invalid edits are rejected by the watcher
	// and the running configuration stays untouched.
	var reloadC <-chan settings.Settings
	if currentCfg.ReloadInterval > 0 && currentCfg.SettingsPath != "" {
		reloadCh := make(chan settings.Settings, 1)
		watcher := settings.NewWatcher(currentCfg.SettingsPath, currentCfg.ReloadInterval, defaultLookup(), logger)
		watchCtx, cancelWatch := context.WithCancel(ctx)
		defer cancelWatch()
		go watcher.Run(watchCtx, func(next settings.Settings) {
			select {
			case reloadCh <- next:
			default:
				select {
				case <-reloadCh:
				default:
				}
				reloadCh <- next
			}
		})
		reloadC = reloadCh
	}

	runMediaFix := func(cfg Config, svc *Service) {
		if !cfg.MediaFix.Enabled {
			return
		}
		// The sweep reads and writes session databases only — never the client
		// configs a manual write-* command owns — and it serialises against
		// itself through the sweep slot. It holds the daemon lock only for its
		// own duration: the daemon is idle between passes, and the periodic
		// sync pass needs the lock then.
		if !svc.AcquireMediaFix() {
			return
		}
		defer svc.ReleaseMediaFix()
		sweepLock, err := acquireLockWait(cfg.LockFile, 30*time.Second)
		if err != nil {
			logger.Error("skipping the session sweep: could not acquire the daemon lock", "error", err)
			return
		}
		defer sweepLock.Unlock()
		// A sweep is bounded work: it holds the daemon lock while it runs, so
		// a deadline is what keeps a large home (or a locked database) from
		// holding the lock indefinitely and starving the sync pass.
		sweepCtx, stopSweep := context.WithTimeout(ctx, cfg.MediaFix.Interval)
		defer stopSweep()
		if fixed, err := svc.runMediaFix(sweepCtx, cfg.MediaFix); err != nil {
			logger.Warn("media-fix failed", "error", err)
		} else if fixed > 0 {
			logger.Info("media-fix: stripped images from sessions", "sessions", fixed)
		}
	}

	// daemonPass runs one pass of the idle loop under the daemon lock, which
	// the daemon no longer holds continuously so the sync pass can take it
	// between sweeps and cycles.
	daemonPass := func(what string, fn func()) {
		passLock, err := acquireLockWait(currentCfg.LockFile, 30*time.Second)
		if err != nil {
			logger.Warn("skipping pass: could not acquire the daemon lock", "pass", what, "error", err)
			return
		}
		defer passLock.Unlock()
		fn()
	}

	if currentCfg.MediaFix.Enabled {
		// Run once immediately on startup to catch any existing problematic sessions.
		go runMediaFix(cfg, service)
	}

	for {
		select {
		case <-ctx.Done():
			logger.Info("shutdown requested; allowlists left unchanged")
			return nil
		case next := <-reloadC:
			daemonPass("settings reload", func() {
				updated := configFromSettings(next, defaultLookup(), currentCfg.SettingsPath)
				if err := updated.Validate(); err != nil {
					logger.Error("reloaded settings rejected; keeping the running configuration", "error", err)
					return
				}
				nextService, err := NewService(updated, logger)
				if err != nil {
					logger.Error("reloaded settings could not be applied", "error", err)
					return
				}
				currentCfg, currentService = updated, nextService
				refreshTicker.Reset(currentCfg.ModelListRefreshInterval)
				cycleTimer.Reset(currentCfg.Interval)
				mediaFixTicker.Reset(currentCfg.MediaFix.Interval)
				limitTicker.Reset(limitIntervalOr(currentCfg))
				if limitsEnabled(currentCfg) {
					limitC = limitTicker.C
				} else {
					limitC = nil
				}
				updateTicker.Reset(updateIntervalOr(currentCfg, 6*time.Hour))
				if updatesEnabled(currentCfg) {
					updateC = updateTicker.C
				} else {
					updateC = nil
				}
				refreshC, cycleC = gated(currentCfg)
				stopBridge()
				stopBridge = startBridge(ctx, currentCfg, logger)
				writeClientConfigs(currentCfg, logger)
				logger.Info("runtime settings applied",
					"interval", currentCfg.Interval,
					"model_list_refresh", currentCfg.ModelListRefreshInterval,
					"concurrency", currentCfg.Concurrency,
					"max_probe_concurrency", currentCfg.MaxProbeConcurrency,
					"probing", currentCfg.ProbingEnabled,
					"media_fix", currentCfg.MediaFix.Enabled,
					"providers", len(currentCfg.Providers),
				)
			})
		case <-limitC:
			// Live limit watcher: re-test limited models/accounts, lift what
			// recovered, and rewrite the client configs from the new state.
			daemonPass("limit recheck", func() {
				currentService.RunLimitRecheck(ctx)
				writeClientConfigs(currentCfg, logger)
			})
		case <-updateC:
			// Self-update: checked between cycles so a running probe or media
			// fix is never interrupted; Apply+Reexec happen in this idle state.
			daemonPass("self-update check", func() {
				autoUpdate(ctx, currentCfg, logger)
			})
		case <-refreshC:
			// Fast path: fetch model list only, register new models immediately
			daemonPass("model list refresh", func() {
				currentService.RunModelListRefresh(ctx)
			})
		case <-mediaFixTicker.C:
			if currentCfg.MediaFix.Enabled {
				go runMediaFix(currentCfg, currentService)
			}
		case <-cycleC:
			// Full cycle: fetch + probe all models, update health + allowlist
			daemonPass("cycle", func() {
				cycleStart := currentService.now()
				report := currentService.RunCycle(ctx)
				if signature := providerSignature(currentCfg); signature != lastProviders {
					lastProviders = signature
					logger.Info("provider set changed; rewriting every client config",
						"providers", len(currentCfg.Providers))
					writeClientConfigs(currentCfg, logger)
				} else if anyApplied(report) {
					// An allowlist that changed mid-cycle (a recovered limit, a new
					// catalog entry) must reach every client config now, not at the
					// next restart: the writers are idempotent, so this is cheap.
					writeClientConfigs(currentCfg, logger)
				}
				now := currentService.now()
				next := cycleStart.Add(currentCfg.Interval)
				if !next.After(now) {
					next = now.Add(currentCfg.Interval)
				}
				if err := writeStatus(currentCfg, report, &next, now); err != nil {
					logger.Error("could not write status", "error", err)
				}
				logReport(report, logger)
				if ctx.Err() != nil {
					logger.Info("shutdown requested during cycle; allowlists left unchanged")
					return
				}
				cycleTimer.Reset(time.Until(next))
			})
		}
	}
}

// limitsEnabled reports whether live limit tracking should run.
func limitsEnabled(cfg Config) bool {
	return cfg.LimitsEnabled && cfg.LimitMonitorInterval > 0
}

// limitIntervalOr returns the limit monitor interval with a sane fallback.
func limitIntervalOr(cfg Config) time.Duration {
	if cfg.LimitMonitorInterval > 0 {
		return cfg.LimitMonitorInterval
	}
	return 5 * time.Minute
}

// updatesEnabled reports whether the daemon should poll the release manifest.
func updatesEnabled(cfg Config) bool {
	return cfg.UpdateEnabled && strings.TrimSpace(cfg.UpdateManifestURL) != "" && cfg.UpdateCheckInterval > 0
}

// updateIntervalOr returns the configured update interval with a sane fallback.
func updateIntervalOr(cfg Config, fallback time.Duration) time.Duration {
	if cfg.UpdateCheckInterval > 0 {
		return cfg.UpdateCheckInterval
	}
	return fallback
}

// providerSignature identifies the set of configured accounts, so the daemon
// can tell when a settings reload added or removed one. Every client's config
// is then rewritten: an account that appeared after startup must reach all the
// software configs, not only the ones that happen to be written later.
func providerSignature(cfg Config) string {
	ids := make([]string, 0, len(cfg.Providers))
	for _, provider := range cfg.Providers {
		policy := provider.ModelsPolicy + "|" + strconv.FormatBool(provider.FreeOnly) + "|" + strconv.Itoa(provider.DefaultMaxTokens) + "|" + provider.ReasoningEffort + "|" + provider.WireAPI + "|" + provider.TierURL
		ids = append(ids, provider.ID+"|"+provider.KeyVar+"|"+provider.BaseURL+"|"+policy)
	}
	sort.Strings(ids)
	return strings.Join(ids, ",")
}

// writeClientConfigs refreshes the downstream client configs (Crush rc, Zed,
// Codex, Hermes, Antigravity, goose) from the Crush allowlists. Write
// failures are logged at Error level so a broken client config does not persist
// silently. When the command was an explicit write-* the caller must return
// non-zero; the daemon's periodic rewrites are non-fatal (a cycle must not
// die because one client config is unreadable).
func writeClientConfigs(cfg Config, logger *slog.Logger) error {
	// Every bridge-pointed client names the bridge credential through its own
	// mechanism (a literal in a 0600 file, or an environment variable for the
	// clients that only take one), so the variable is exported once, here,
	// into the shell rc files those clients launch from.
	if err := ensureBridgeCredentialExport(cfg, logger); err != nil {
		logger.Error("bridge credential export failed", "error", err)
		return err
	}
	if err := WriteCrushrc(cfg, logger); err != nil {
		logger.Error("crush rc write failed", "error", err)
		return err
	}
	if cfg.ZedEnabled {
		if err := WriteZedSettings(cfg, logger); err != nil {
			logger.Error("zed settings write failed", "error", err)
			return err
		}
	}
	if err := WriteCodexConfig(cfg, logger); err != nil {
		logger.Error("codex config write failed", "error", err)
		return err
	}
	if err := WriteHermesConfig(cfg, logger); err != nil {
		logger.Error("hermes config write failed", "error", err)
		return err
	}
	if err := WriteAntigravityConfig(cfg, logger); err != nil {
		logger.Error("antigravity config write failed", "error", err)
		return err
	}
	if err := WriteGooseConfig(cfg, logger); err != nil {
		logger.Error("goose config write failed", "error", err)
		return err
	}
	if err := WriteDeepAICodeConfig(cfg, logger); err != nil {
		logger.Error("deepai-code config write failed", "error", err)
		return err
	}
	if err := WriteClaudeConfig(cfg, logger); err != nil {
		logger.Error("claude config write failed", "error", err)
		return err
	}
	return nil
}

// logStartup reports the effective configuration so a misconfigured daemon is
// obvious from the first lines of the log.
func logStartup(cfg Config, logger *slog.Logger) {
	logger.Info("service started",
		"settings", cfg.SettingsPath,
		"interval", cfg.Interval,
		"model_list_refresh", cfg.ModelListRefreshInterval,
		"probe_timeout", cfg.ProbeTimeout,
		"provider_timeout", cfg.ProviderTimeout,
		"models_timeout", cfg.ModelsTimeout,
		"concurrency", cfg.Concurrency,
		"max_probe_concurrency", cfg.MaxProbeConcurrency,
		"reload_interval", cfg.ReloadInterval,
		"probing", cfg.ProbingEnabled,
		"providers", len(cfg.Providers),
	)
	for _, warning := range cfg.Warnings {
		logger.Warn("provider discovery", "warning", warning)
	}
}

// withLock serializes a config-writing command with a running daemon.
func withLock(cfg Config, fn func() error) error {
	if dir := filepath.Dir(cfg.LockFile); dir != "" {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			return err
		}
	}
	// Wait for a running cycle instead of failing an operator's write command
	// instantly: a full probe cycle (media probes are slow on purpose) can
	// hold the lock for many minutes.
	lock, err := acquireLockWait(cfg.LockFile, 30*time.Second)
	if err != nil {
		return err
	}
	defer lock.Unlock()
	return fn()
}

// providerFailures counts providers whose cycle reported an error.
// providerFailures counts providers whose update genuinely failed. A deferred
// provider (nothing due, or transiently unavailable with its previous allowlist
// kept) is not a failure: counting those made every overloaded pass fail the
// sync unit even though the cycle did exactly what it should.
func providerFailures(report CycleReport) int {
	count := 0
	for _, provider := range report.Providers {
		if provider.Error != nil && !provider.Applied && !provider.Deferred {
			count++
		}
	}
	return count
}

// buildLogger applies the configured log level and destination (stderr,
// stdout, or a file path).
func buildLogger(cfg Config, fallback *slog.Logger) (*slog.Logger, io.Closer) {
	level := slog.LevelInfo
	switch strings.ToLower(strings.TrimSpace(cfg.Logging.Level)) {
	case "debug":
		level = slog.LevelDebug
	case "warn", "warning":
		level = slog.LevelWarn
	case "error":
		level = slog.LevelError
	}
	var output io.Writer = os.Stderr
	var closer io.Closer = nil
	switch out := strings.TrimSpace(cfg.Logging.Output); out {
	case "", "stderr":
		output = os.Stderr
	case "stdout":
		output = os.Stdout
	default:
		file, err := os.OpenFile(out, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
		if err != nil {
			fallback.Warn("could not open log file; using stderr", "path", out, "error", err)
		} else {
			output = file
			closer = file
		}
	}
	return slog.New(slog.NewTextHandler(output, &slog.HandlerOptions{Level: level})), closer
}

func logReport(report CycleReport, logger *slog.Logger) {
	if report.TimedOut {
		logger.Warn("cycle hit the probe deadline; completed probe results were applied")
	}
	for _, provider := range report.Providers {
		attrs := []any{
			"provider", provider.ID,
			"total", provider.Total,
			"available", provider.Available,
			"observed", provider.ObservedAvailable,
			"previous", provider.PreviousAvailable,
			"applied", provider.Applied,
			"reason", provider.Reason,
			"tier", provider.Tier,
		}
		if provider.Error != nil {
			attrs = append(attrs, "error", *provider.Error)
		}
		logger.Info("provider report", attrs...)
	}
}

// RegisterCircuitBreaker creates and registers circuit breakers for each provider
func RegisterCircuitBreakers(providers []Provider, logger *slog.Logger) map[string]*circuit.Breaker {
	breakers := make(map[string]*circuit.Breaker)
	for _, p := range providers {
		breakers[p.ID] = circuit.GetOrCreateBreaker("provider_"+p.ID, logger)
	}
	return breakers
}

// anyApplied reports whether the cycle applied at least one provider update.
func anyApplied(report CycleReport) bool {
	for _, provider := range report.Providers {
		if provider.Applied {
			return true
		}
	}
	return false
}
