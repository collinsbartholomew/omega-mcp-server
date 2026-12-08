//go:build windows

package autosvc

import "omega/internal/fsx"

// replaceFile replaces newpath with oldpath.
//
// The shared fsx.Replace implements the Windows dance: os.Rename already maps
// to MoveFileEx(MOVEFILE_REPLACE_EXISTING), but Windows refuses in two cases
// Unix allows: the destination is read-only (ERROR_ACCESS_DENIED) or another
// process holds it open without FILE_SHARE_DELETE (ERROR_SHARING_VIOLATION,
// common with editors, indexers and antivirus). It retries briefly after
// clearing the read-only bit and falls back to moving the destination aside,
// so a failure can never leave the user without either file.
func replaceFile(oldpath, newpath string) error {
	return fsx.Replace(oldpath, newpath)
}
