// Package fsx holds the cross-platform file primitives the daemon needs:
// an atomic replace that also works on Windows, where os.Rename fails when the
// destination is read-only or held open by another process.
//
// The package is deliberately tiny: it exists so the settings writer, the
// self-updater and the client writers all use the same replacement technique
// instead of each growing its own platform-specific copy.
package fsx

// Replace atomically replaces dst with src.
//
// On Unix this is a rename over the destination: the file is swapped in one
// step, the destination's inode is unlinked and any process that still holds
// it open keeps reading the old image.
//
// On Windows the destination may be read-only or locked by an editor, an
// indexer or antivirus software, so the replacement is retried briefly after
// the read-only attribute is cleared, and finally falls back to moving the
// destination aside so a failure never leaves the user without either file.
//
// The mode of src is preserved: Replace never changes file permissions.
func Replace(src, dst string) error {
	return replace(src, dst)
}
