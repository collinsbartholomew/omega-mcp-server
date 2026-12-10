// Package installer installs the daemon as a privileged system service on
// Linux (systemd), macOS (launchd) and Windows (sc.exe), and uninstalls it.
//
// A plan is a list of steps (write a unit file, run a command) so `--dry-run`
// can print exactly what would happen before touching anything.
package installer

import (
	"fmt"
	"log/slog"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

// Options selects what to install.
type Options struct {
	// BinaryPath is the executable the service should run (default: this one).
	BinaryPath string
	// DryRun prints the plan without writing files or running commands.
	DryRun bool
	// User installs a per-user service (Linux user unit, macOS LaunchAgent) and
	// does not require root.
	User bool
	// WithTimer also installs the periodic model-sync schedule.
	WithTimer bool
	// UnitName is the service name (default: omega-auto-services).
	UnitName string
	// InstallDir overrides where the binaries are placed (Windows Program
	// Files by default); every other platform installs the unit only.
	InstallDir string
	// Version is recorded in Add/Remove Programs on Windows.
	Version string
}

// Step is one filesystem or command action.
type Step struct {
	Description string
	WriteFile   string
	Content     string
	Mode        os.FileMode
	Command     []string
}

// Plan is an ordered list of steps.
type Plan struct {
	Steps []Step
	// NeedsRoot reports whether the plan writes privileged locations.
	NeedsRoot bool
}

func (o Options) normalized() (Options, error) {
	if strings.TrimSpace(o.BinaryPath) == "" {
		exe, err := os.Executable()
		if err != nil {
			return o, err
		}
		resolved, err := filepath.EvalSymlinks(exe)
		if err == nil {
			exe = resolved
		}
		o.BinaryPath = exe
	}
	if o.UnitName == "" {
		o.UnitName = "omega-auto-services"
	}
	if !filepath.IsAbs(o.BinaryPath) {
		return o, fmt.Errorf("binary path must be absolute, got %q", o.BinaryPath)
	}
	return o, nil
}

// Install builds the platform install plan.
func Install(options Options) (Plan, error) {
	o, err := options.normalized()
	if err != nil {
		return Plan{}, err
	}
	return installPlan(o)
}

// Uninstall builds the platform uninstall plan.
func Uninstall(options Options) (Plan, error) {
	o, err := options.normalized()
	if err != nil {
		return Plan{}, err
	}
	return uninstallPlan(o)
}

// Apply executes (or, in dry-run mode, prints) a plan. A nil logger is
// replaced by the default rather than panicking: cmd/setup calls Apply with
// none, and a setup that dies on its first command leaves no service behind.
func (p Plan) Apply(dryRun bool, logger *slog.Logger) error {
	if logger == nil {
		logger = slog.Default()
	}
	for _, step := range p.Steps {
		if dryRun {
			fmt.Printf("[dry-run] %s\n", step.Description)
			if step.WriteFile != "" {
				fmt.Printf("          write %s (%s)\n", step.WriteFile, step.Mode)
			}
			if len(step.Command) > 0 {
				fmt.Printf("          run %s\n", strings.Join(step.Command, " "))
			}
			continue
		}
		if step.WriteFile != "" {
			if err := os.MkdirAll(filepath.Dir(step.WriteFile), 0o755); err != nil {
				return fmt.Errorf("%s: %w", step.Description, err)
			}
			if err := os.WriteFile(step.WriteFile, []byte(step.Content), step.Mode); err != nil {
				return fmt.Errorf("%s: %w", step.Description, err)
			}
			logger.Info("installed file", "path", step.WriteFile, "mode", fmt.Sprintf("%04o", step.Mode))
		}
		if len(step.Command) > 0 {
			command := exec.Command(step.Command[0], step.Command[1:]...)
			output, err := command.CombinedOutput()
			if err != nil {
				return fmt.Errorf("%s: %v: %s", step.Description, err, strings.TrimSpace(string(output)))
			}
			logger.Info("ran command", "command", strings.Join(step.Command, " "), "output", strings.TrimSpace(string(output)))
		}
	}
	return nil
}

// Summary renders the plan for humans.
func (p Plan) Summary() string {
	var b strings.Builder
	for _, step := range p.Steps {
		b.WriteString("- ")
		b.WriteString(step.Description)
		b.WriteString("\n")
	}
	return b.String()
}
