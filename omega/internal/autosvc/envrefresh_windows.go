//go:build windows

package autosvc

// envrefresh_windows.go writes the managed credentials into the per-user
// environment, which is where a GUI-launched client on Windows inherits them
// from (env.go in autosvc and settings/env.go read ordinary environment
// variables on every platform).

import (
	"fmt"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

// The constants and the SendMessageTimeout proc are declared here because
// x/sys/windows exposes neither.
const (
	hwndBroadcast   = 0xffff
	wmSettingChange = 0x001A
	smtoAbortIfHung = 0x0002
)

var (
	moduser32               = syscall.NewLazyDLL("user32.dll")
	procSendMessageTimeoutW = moduser32.NewProc("SendMessageTimeoutW")
)

// writeUserEnvVar sets a variable in HKCU\Environment so a launch that does
// not inherit the writing shell still sees it, and broadcasts
// WM_SETTINGCHANGE so running shells pick the change up without a logoff.
func writeUserEnvVar(name, value string) error {
	key, err := registry.OpenKey(registry.CURRENT_USER, `Environment`, registry.SET_VALUE|registry.QUERY_VALUE)
	if err != nil {
		return fmt.Errorf("opening HKCU\\Environment: %w", err)
	}
	defer key.Close()
	if err := key.SetStringValue(name, value); err != nil {
		return fmt.Errorf("setting %s: %w", name, err)
	}
	return broadcastEnvironmentChange()
}

// broadcastEnvironmentChange tells the shell (and anything else listening) to
// re-read the environment, which is what makes a newly exported credential
// visible to a terminal that was already open.
func broadcastEnvironmentChange() error {
	env, err := windows.UTF16PtrFromString("Environment")
	if err != nil {
		return err
	}
	_, _, _ = procSendMessageTimeoutW.Call(
		hwndBroadcast, wmSettingChange, 0,
		uintptr(unsafe.Pointer(env)), smtoAbortIfHung, 2000, 0)
	// A failure only means no window was listening; the value is written either
	// way, so the broadcast is best-effort by design.
	return nil
}

// unsafePointer is the one reflection-free way to hand a *uint16 to the Win32
// call without importing unsafe directly in this file's hot path.
func unsafePointer(ptr *uint16) uintptr {
	return uintptr(unsafe.Pointer(ptr))
}
