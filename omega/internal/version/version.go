// Package version carries the build identity injected at link time.
//
// The release pipeline sets these with -ldflags:
//
//	-X omega/internal/version.Version=1.4.2
//	-X omega/internal/version.Commit=<sha>
//	-X omega/internal/version.BuildDate=<RFC3339>
package version

import (
	"fmt"
	"runtime"
)

// Version is the semantic version of the binary ("devel" for local builds).
var Version = "devel"

// Commit is the git revision the binary was built from.
var Commit = "unknown"

// BuildDate is the RFC3339 build timestamp.
var BuildDate = "unknown"

// String renders "1.4.2 (abc1234, 2026-12-07T12:00:00Z)".
func String() string {
	return fmt.Sprintf("%s (%s, %s)", Version, Commit, BuildDate)
}

// Platform identifies the current target as "goos-goarch" (linux-amd64).
func Platform() string {
	return runtime.GOOS + "-" + runtime.GOARCH
}

// IsRelease reports whether the binary carries a real release version.
func IsRelease() bool {
	return Version != "" && Version != "devel"
}
