// Command packager builds the OS packages from the binaries a release already
// produced. Each argument names one binary as installed-name=path@arch; a name
// ending in .service or .timer is a unit file shared by every architecture. The
// output directory receives a .deb and an .rpm per architecture, a Homebrew
// formula and a checksum manifest, ready for the release workflow to upload.
package main

import (
	"flag"
	"fmt"
	"os"
	"strings"

	"omega/internal/packaging"
)

func main() {
	var (
		out        = flag.String("out", "dist/packages", "output directory")
		maintainer = flag.String("maintainer", "Omega <noreply@example.com>", "package maintainer")
		ver        = flag.String("version", "", "release version (defaults to the built-in one)")
	)
	flag.Parse()
	binaries := map[string]map[string]string{}
	units := map[string]string{}
	for _, arg := range flag.Args() {
		name, rest, ok := strings.Cut(arg, "=")
		if !ok {
			fmt.Fprintf(os.Stderr, "expected name=path@arch, got %q\n", arg)
			os.Exit(2)
		}
		path, arch := splitArch(rest)
		if strings.HasSuffix(name, ".service") || strings.HasSuffix(name, ".timer") {
			units[name] = path
			continue
		}
		if binaries[arch] == nil {
			binaries[arch] = map[string]string{}
		}
		binaries[arch][name] = path
	}
	if len(binaries) == 0 {
		fmt.Fprintln(os.Stderr, "usage: packager --out DIR [--maintainer WHO] name=path@arch [name=path@arch ...]")
		os.Exit(2)
	}
	arches := []string{"amd64", "arm64"}
	archNames := map[string][2]string{
		"amd64": {"amd64", "x86_64"},
		"arm64": {"arm64", "aarch64"},
	}
	var targets []packaging.Target
	for _, arch := range arches {
		if len(binaries[arch]) == 0 {
			continue
		}
		names := archNames[arch]
		targets = append(targets, packaging.Target{
			DebArch: names[0], RpmArch: names[1], Binaries: binaries[arch],
		})
	}
	if err := packaging.Build(packaging.Options{
		Version: *ver, Output: *out, Targets: targets, Units: units, Maintainer: *maintainer,
	}); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	if err := packaging.WriteChecksums(*out); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	fmt.Println("packages written to", *out)
}

// knownArches are the architectures this tool builds packages for. Only a
// suffix naming one of them is treated as an arch: an absolute path may itself
// contain an "@" (this project lives under a directory that does), so splitting
// on the last "@" alone would mangle the path.
var knownArches = map[string]bool{"amd64": true, "arm64": true}

// splitArch splits "path@arch" into the path and the architecture.
func splitArch(value string) (path, arch string) {
	if at := strings.LastIndex(value, "@"); at >= 0 && knownArches[value[at+1:]] {
		return value[:at], value[at+1:]
	}
	return value, "amd64"
}
