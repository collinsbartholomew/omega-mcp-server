package autosvc

// projectcli.go implements `omega-auto-services project`, the operator surface
// of the per-project configuration: scan the workspace for agent folders,
// generate or refresh one project's config, restore it from the backup the
// writer keeps, or print what is on disk.

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
)

// syncProjectConfigs scans the configured roots and refreshes the per-project
// configs. It runs once per daemon start (run/once), never in the cycle loop,
// so a slow home directory cannot slow probing. The scan is run in a goroutine
// with a deadline so that startup is not blocked by a large tree.
func syncProjectConfigs(cfg Config, logger *slog.Logger) {
	roots := ProjectScanRoots(defaultLookup())
	if len(roots) == 0 {
		return
	}
	// The scan itself is bounded by projectScanMaxDepth and the skip list; the
	// deadline here bounds it in wall time too, and stops being a decorator
	// only if the walk checks the clock - which it now does.
	go func() {
		scanCtx, cancel := context.WithTimeout(context.Background(), projectScanBudget)
		defer cancel()
		count, err := runProjectConfigSyncWithin(scanCtx, roots, cfg, logger)
		if err != nil {
			logger.Warn("project config sync failed", "error", err)
		}
		if count > 0 {
			logger.Info("project configs synced", "projects", count, "roots", roots)
		}
	}()
}

func runProjectCommand(args []string, cfg Config, logger *slog.Logger) int {
	if len(args) == 0 {
		fmt.Fprintln(os.Stderr, "usage: omega-auto-services project <scan|generate|restore|show> [path]")
		return 2
	}
	sub := args[0]
	rest := args[1:]
	switch sub {
	case "scan":
		roots := rest
		if len(roots) == 0 {
			roots = ProjectScanRoots(defaultLookup())
		}
		if len(roots) == 0 {
			fmt.Fprintln(os.Stderr, "no scan roots: pass a path or set OMEGA_PROJECT_ROOTS")
			return 2
		}
		projects := findAgentProjects(roots)
		for _, project := range projects {
			agents := detectAgents(project)
			status := "config missing"
			if _, err := os.Stat(ProjectConfigPath(project)); err == nil {
				status = "config present"
			} else {
				path, err := GenerateProjectConfig(project, cfg, logger)
				if err != nil {
					fmt.Printf("%s [%s] generation failed: %v\n", project, strings.Join(agents, ","), err)
					continue
				}
				status = "config created: " + path
			}
			fmt.Printf("%s [%s] %s\n", project, strings.Join(agents, ","), status)
		}
		fmt.Printf("%d project(s) found\n", len(projects))
		return 0
	case "generate":
		if len(rest) == 0 {
			fmt.Fprintln(os.Stderr, "usage: omega-auto-services project generate <path>")
			return 2
		}
		for _, project := range rest {
			path, err := GenerateProjectConfig(project, cfg, logger)
			if err != nil {
				fmt.Fprintf(os.Stderr, "%s: %v\n", project, err)
				return 1
			}
			fmt.Println(path)
		}
		return 0
	case "restore":
		if len(rest) == 0 {
			fmt.Fprintln(os.Stderr, "usage: omega-auto-services project restore <path>")
			return 2
		}
		for _, project := range rest {
			if err := RestoreProjectConfig(project, logger); err != nil {
				fmt.Fprintf(os.Stderr, "%s: %v\n", project, err)
				return 1
			}
			fmt.Println(ProjectConfigPath(project) + " restored")
		}
		return 0
	case "show":
		if len(rest) == 0 {
			fmt.Fprintln(os.Stderr, "usage: omega-auto-services project show <path>")
			return 2
		}
		for _, project := range rest {
			path := ProjectConfigPath(project)
			data, err := os.ReadFile(path)
			if err != nil {
				fmt.Fprintf(os.Stderr, "%s: %v\n", project, err)
				return 1
			}
			var doc ProjectConfig
			if err := json.Unmarshal(data, &doc); err != nil {
				fmt.Fprintf(os.Stderr, "%s: %v\n", project, err)
				return 1
			}
			fmt.Printf("project: %s\nagents: %s\nsettings: families=%s models_policy=%s bridge=%s\n",
				doc.Project, strings.Join(doc.Agents, ","),
				strings.Join(doc.Settings.Families, ","), doc.Settings.ModelsPolicy, doc.Settings.BridgeURL)
			fmt.Printf("file: %s\n", path)
			if _, err := os.Stat(filepath.Join(filepath.Dir(path), projectConfigBackup)); err == nil {
				fmt.Println("backup: present (restore with: omega-auto-services project restore " + project + ")")
			} else {
				fmt.Println("backup: none yet")
			}
		}
		return 0
	default:
		fmt.Fprintf(os.Stderr, "unknown project subcommand %q (scan|generate|restore|show)\n", sub)
		return 2
	}
}
