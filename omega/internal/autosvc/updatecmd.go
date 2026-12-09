package autosvc

import (
	"context"
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"log/slog"
	"os"
	"strings"
	"time"

	"omega/internal/installer"
	"omega/internal/updater"
	"omega/internal/version"
)

func updateUsage() {
	fmt.Fprintln(os.Stderr, "usage: omega-auto-services update <check|apply|status|keygen|sign|verify> [--restart]")
	fmt.Fprintln(os.Stderr, "  keygen   print a release signing keypair (public half is pinned in the settings)")
	fmt.Fprintln(os.Stderr, "  sign     sign a release file with a private key")
	fmt.Fprintln(os.Stderr, "  verify   check a downloaded file against its .sig with the pinned key")
	fmt.Fprintln(os.Stderr, "  check    ask the release manifest whether a newer version exists")
	fmt.Fprintln(os.Stderr, "  apply    download, verify and install the newest release (--restart re-execs now)")
	fmt.Fprintln(os.Stderr, "  status   show the configured update policy")
}

// runUpdateCommand implements `auto-services update ...`.
func runUpdateCommand(args []string, cfg Config, logger *slog.Logger) int {
	if len(args) == 0 {
		updateUsage()
		return 2
	}
	if !cfg.UpdateEnabled || strings.TrimSpace(cfg.UpdateManifestURL) == "" {
		if args[0] != "verify" {
			fmt.Fprintln(os.Stderr, "self-update is disabled; set update.enabled=true and update.manifest_url to a latest.json or GitHub releases endpoint")
			return 1
		}
	}
	client := updater.HTTPClient()
	switch args[0] {
	case "keygen":
		return runUpdateKeygen(logger)
	case "sign":
		return runUpdateSign(args[1:], logger)
	case "verify":
		return runUpdateVerify(args[1:], cfg, logger)
	case "status":
		out, _ := json.MarshalIndent(map[string]any{
			"current_version":  version.Version,
			"platform":         version.Platform(),
			"enabled":          cfg.UpdateEnabled,
			"manifest_url":     cfg.UpdateManifestURL,
			"check_interval":   cfg.UpdateCheckInterval.String(),
			"auto_apply":       cfg.UpdateAutoApply,
			"allow_prerelease": cfg.UpdateAllowPrerelease,
			"require_checksum": cfg.UpdateRequireChecksum,
		}, "", "  ")
		fmt.Println(string(out))
		return 0
	case "check":
		ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
		defer cancel()
		update, err := updater.Check(ctx, client, cfg.UpdateManifestURL, version.Version, cfg.UpdateAllowPrerelease)
		if err != nil {
			logger.Error("update check failed", "error", err)
			return 1
		}
		out, _ := json.MarshalIndent(map[string]any{
			"current":   update.Current,
			"remote":    update.Remote.Version,
			"available": update.Available,
			"platform":  update.Platform,
			"artifact":  update.Artifact.Name,
			"sha256":    update.Artifact.SHA256,
			"notes":     update.Remote.Notes,
		}, "", "  ")
		fmt.Println(string(out))
		return 0
	case "apply":
		ctx, cancel := context.WithTimeout(context.Background(), 10*time.Minute)
		defer cancel()
		update, err := updater.Check(ctx, client, cfg.UpdateManifestURL, version.Version, cfg.UpdateAllowPrerelease)
		if err != nil {
			logger.Error("update check failed", "error", err)
			return 1
		}
		if !update.Available {
			fmt.Printf("already up to date (%s)\n", update.Current)
			return 0
		}
		executable, err := os.Executable()
		if err != nil {
			logger.Error("cannot locate the running binary", "error", err)
			return 1
		}
		if err := updater.Apply(ctx, client, cfg.UpdateManifestURL, update.Artifact, executable, cfg.UpdateRequireChecksum, cfg.UpdatePublicKey); err != nil {
			logger.Error("update failed", "error", err)
			return 1
		}
		fmt.Printf("installed %s at %s\n", update.Remote.Version, executable)
		for _, arg := range args[1:] {
			if arg == "--restart" {
				if err := updater.Reexec(executable); err != nil {
					logger.Error("re-exec failed; restart the service to use the new version", "error", err)
					return 1
				}
			}
		}
		return 0
	case "help", "-h", "--help":
		updateUsage()
		return 0
	}
	updateUsage()
	return 2
}

// autoUpdate is the daemon-side check: it never interrupts an in-flight cycle
// and only re-execs from the idle select loop.
func autoUpdate(ctx context.Context, cfg Config, logger *slog.Logger) {
	client := updater.HTTPClient()
	update, err := updater.Check(ctx, client, cfg.UpdateManifestURL, version.Version, cfg.UpdateAllowPrerelease)
	if err != nil {
		logger.Warn("update check failed", "error", err)
		return
	}
	if !update.Available {
		logger.Info("already up to date", "version", version.Version)
		return
	}
	logger.Info("update available", "current", version.Version, "remote", update.Remote.Version, "notes", update.Remote.Notes)
	if !cfg.UpdateAutoApply {
		logger.Info("update not applied: auto_apply is disabled")
		return
	}
	executable, err := os.Executable()
	if err != nil {
		logger.Error("cannot locate the running binary", "error", err)
		return
	}
	if err := updater.Apply(ctx, client, cfg.UpdateManifestURL, update.Artifact, executable, cfg.UpdateRequireChecksum, cfg.UpdatePublicKey); err != nil {
		logger.Error("update failed; keeping the running version", "error", err)
		return
	}
	logger.Info("binary updated; re-executing to apply it", "version", update.Remote.Version)
	if err := updater.Reexec(executable); err != nil {
		logger.Error("re-exec failed; the new version applies on the next service restart", "error", err)
	}
}

func installUsage() {
	fmt.Fprintln(os.Stderr, "usage: omega-auto-services install|uninstall [--dry-run] [--user] [--no-timer] [--bin PATH]")
	fmt.Fprintln(os.Stderr, "  --dry-run   print the plan without writing files or running commands")
	fmt.Fprintln(os.Stderr, "  --user      install a per-user service (Linux user unit / macOS LaunchAgent)")
	fmt.Fprintln(os.Stderr, "  --no-timer  do not install the periodic model-sync schedule")
	fmt.Fprintln(os.Stderr, "  --bin PATH  binary to install (default: this executable)")
}

// runInstallerCommand implements `install` and `uninstall`. Installing a
// system service needs root/Administrator; the check is explicit so the
// failure explains itself.
func runInstallerCommand(command string, args []string, logger *slog.Logger) int {
	options := installer.Options{WithTimer: true, Version: version.String()}
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--dry-run":
			options.DryRun = true
		case "--user":
			options.User = true
		case "--no-timer":
			options.WithTimer = false
		case "--bin":
			if i+1 >= len(args) {
				fmt.Fprintln(os.Stderr, "--bin requires a path")
				return 2
			}
			options.BinaryPath = args[i+1]
			i++
		default:
			installUsage()
			return 2
		}
	}

	build := installer.Install
	if command == "uninstall" {
		build = installer.Uninstall
	}
	// On Windows a setup that needs Administrator cannot simply refuse: it
	// re-executes itself elevated, so a double-clicked installer shows the
	// UAC prompt a normal application setup shows and this process waits for
	// the elevated child's verdict.
	if elevated, err := installer.EnsureElevated(os.Args[1:]); err != nil {
		logger.Error("could not request administrator rights", "error", err)
		return 1
	} else if elevated {
		logger.Info("waiting for the elevated setup to finish")
		return 0
	}
	plan, err := build(options)
	if err != nil {
		logger.Error("could not build the install plan", "error", err)
		return 1
	}
	if plan.NeedsRoot && !options.DryRun && !installer.IsPrivileged() {
		fmt.Fprintln(os.Stderr, "this install writes a system service and must run as root/Administrator (try sudo, or --user for a per-user service)")
		return 1
	}
	if options.DryRun {
		fmt.Print(plan.Summary())
	}
	if err := plan.Apply(options.DryRun, logger); err != nil {
		logger.Error(command+" failed", "error", err)
		return 1
	}
	if !options.DryRun {
		logger.Info(command+" complete", "binary", options.BinaryPath, "user", options.User, "timer", options.WithTimer)
	}
	return 0
}

// decodeSigningKey decodes the pinned release signing key. A malformed key is
// reported as empty rather than aborting the configuration load: an update
// then runs on the checksum alone, which is what the setting asked for.
func decodeSigningKey(encoded string) []byte {
	trimmed := strings.TrimSpace(encoded)
	if trimmed == "" {
		return nil
	}
	key, err := base64.StdEncoding.DecodeString(trimmed)
	if err != nil || len(key) != ed25519.PublicKeySize {
		return nil
	}
	return key
}

// runUpdateVerify checks a downloaded release file against its detached
// signature. It is deliberately offline: an operator, or CI, can verify an
// artifact with the pinned key before it is installed anywhere, which is the
// check a self-update performs in the middle of Apply.
func runUpdateVerify(args []string, cfg Config, logger *slog.Logger) int {
	if len(args) < 1 || len(args) > 2 {
		fmt.Fprintln(os.Stderr, "usage: omega-auto-services update verify <file> [public-key-file]")
		return 2
	}
	key := cfg.UpdatePublicKey
	if len(args) == 2 {
		loaded, err := updater.LoadPublicKey(args[1])
		if err != nil {
			logger.Error("cannot read the public key", "error", err)
			return 1
		}
		key = loaded
	}
	if len(key) == 0 {
		fmt.Fprintln(os.Stderr, "no pinned public key: pass a public key file or set update.public_key")
		return 2
	}
	if err := updater.VerifyFile(args[0], key); err != nil {
		logger.Error("signature verification failed", "file", args[0], "error", err)
		return 1
	}
	logger.Info("signature verified", "file", args[0])
	return 0
}

// runUpdateKeygen prints a fresh signing keypair: the public half is pinned in
// the settings (update.public_key), the private half stays on the build host
// and signs the release.
func runUpdateKeygen(logger *slog.Logger) int {
	public, private, err := updater.GenerateSigningKey()
	if err != nil {
		logger.Error("key generation failed", "error", err)
		return 1
	}
	fmt.Println("# release signing keypair (Ed25519)")
	fmt.Println("# 1. set update.public_key to the public half below")
	fmt.Println("# 2. keep the private half on the build host and sign with")
	fmt.Println("      omega-auto-services update sign <file> <private-key-file>")
	fmt.Println("public_key: " + base64.StdEncoding.EncodeToString(public))
	fmt.Print("private_key: " + base64.StdEncoding.EncodeToString(private) + "\n")
	return 0
}

// runUpdateSign signs one file and writes the detached signature beside it.
func runUpdateSign(args []string, logger *slog.Logger) int {
	if len(args) != 2 {
		fmt.Fprintln(os.Stderr, "usage: omega-auto-services update sign <file> <private-key-file>")
		return 2
	}
	private, err := updater.LoadSigningKey(args[1])
	if err != nil {
		logger.Error("cannot read the private key", "error", err)
		return 1
	}
	if err := updater.SignFile(args[0], private); err != nil {
		logger.Error("signing failed", "error", err)
		return 1
	}
	logger.Info("signed", "file", args[0], "signature", args[0]+".sig")
	return 0
}
