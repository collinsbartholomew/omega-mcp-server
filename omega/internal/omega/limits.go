// Package omega holds cross-binary runtime guards shared by every entry
// point.
package omega

import (
	"runtime/debug"
	"strconv"
	"strings"
)

// ApplyMemoryLimit sets Go's soft memory limit so the GC starts working before
// the systemd unit's MemoryMax kills the daemon. The value comes from
// OMEGA_MEMORY_LIMIT_MIB (default 512, the unit's MemoryHigh+MemoryMax budget
// gives the daemon headroom); zero or a nonsense value leaves Go's default.
func ApplyMemoryLimit(rawMiB string) int {
	mib, err := strconv.Atoi(strings.TrimSpace(rawMiB))
	if err != nil || mib <= 0 {
		mib = 512
	}
	total := int64(mib) << 20
	if total <= 0 {
		return 0
	}
	debug.SetMemoryLimit(total)
	return mib
}
