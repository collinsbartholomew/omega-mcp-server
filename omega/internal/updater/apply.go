package updater

import (
	"archive/tar"
	"archive/zip"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"

	"omega/internal/fsx"
)

// Apply downloads the artifact, verifies its checksum, extracts the binary and
// replaces targetPath atomically. The previous binary is kept as
// "<target>.previous" so a bad roll-out can be restored by hand.
//
// The running process keeps executing the old image (Unix unlinks it), so the
// replacement itself never interrupts work; the caller re-execs afterwards.
// Apply downloads the artifact, verifies it (checksum always, signature when
// a key is pinned), and installs it. A release that publishes a signature
// which does not verify is refused: the checksum and the signature live at the
// same URL, so only the signature ties the bytes to the key.
func Apply(ctx context.Context, client *http.Client, manifestURL string, artifact Artifact, targetPath string, requireChecksum bool, publicKey []byte) error {
	if client == nil {
		client = HTTPClient()
	}
	if requireChecksum && strings.TrimSpace(artifact.SHA256) == "" {
		return errors.New("release artifact has no sha256; refusing to update")
	}
	url := strings.TrimSpace(artifact.URL)
	if url == "" {
		url = resolveArtifactURL(manifestURL, artifact.Name)
	}
	if url == "" {
		return errors.New("cannot resolve the artifact download URL")
	}
	if err := requireHTTPS(url, "artifact"); err != nil {
		return err
	}

	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return err
	}
	resp, err := client.Do(req)
	if err != nil {
		return err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("download %s: HTTP %d", artifact.Name, resp.StatusCode)
	}
	// A truncated download is caught by the size check even when the checksum
	// verification is disabled: the manifest publishes both, so use both.
	if artifact.Size > 0 && resp.ContentLength > 0 && resp.ContentLength != artifact.Size {
		return fmt.Errorf("download %s: Content-Length %d does not match manifest size %d", artifact.Name, resp.ContentLength, artifact.Size)
	}
	// The artifact streams straight to the temp file the binary will be
	// installed from: reading it whole into RAM and then copying the member
	// out of that buffer cost twice the artifact size on a unit the systemd
	// unit caps at MemoryMax=512M. The checksum is computed while it copies,
	// so nothing is held for it either.
	dir := filepath.Dir(targetPath)
	downloadTemp, err := os.CreateTemp(dir, ".omega-update-download-*")
	if err != nil {
		return err
	}
	downloadName := downloadTemp.Name()
	defer func() { _ = os.Remove(downloadName) }()
	hasher := sha256.New()
	copied, err := io.Copy(io.MultiWriter(downloadTemp, hasher), io.LimitReader(resp.Body, maxArtifactBytes))
	if err != nil {
		_ = downloadTemp.Close()
		return fmt.Errorf("download %s: %w", artifact.Name, err)
	}
	if copied >= maxArtifactBytes {
		_ = downloadTemp.Close()
		return fmt.Errorf("download %s: larger than the %d-byte cap", artifact.Name, int64(maxArtifactBytes))
	}
	if artifact.Size > 0 && copied != artifact.Size {
		_ = downloadTemp.Close()
		return fmt.Errorf("download %s: %d bytes on disk, manifest says %d", artifact.Name, copied, artifact.Size)
	}
	if requireChecksum {
		sum := hex.EncodeToString(hasher.Sum(nil))
		if !strings.EqualFold(sum, artifact.SHA256) {
			_ = downloadTemp.Close()
			return fmt.Errorf("checksum mismatch for %s: expected %s, got %s", artifact.Name, artifact.SHA256, sum)
		}
	}
	if len(publicKey) > 0 {
		// Ed25519 signs the message itself rather than a digest, so the
		// verification reads the file once; everything else streams.
		payload, readErr := os.ReadFile(downloadName)
		if readErr != nil {
			_ = downloadTemp.Close()
			return readErr
		}
		if err := verifyArtifactSignature(ctx, client, manifestURL, artifact, payload, publicKey); err != nil {
			_ = downloadTemp.Close()
			return err
		}
	}

	binary, err := extractBinaryFromFile(artifact.Name, downloadName)
	if err != nil {
		_ = downloadTemp.Close()
		return err
	}
	if len(binary) == 0 {
		_ = downloadTemp.Close()
		return errors.New("archive does not contain the auto-services binary")
	}
	_ = downloadTemp.Close()

	// The install image is its own temp file, synced and renamed into place.
	temp, err := os.CreateTemp(dir, ".omega-update-*")
	if err != nil {
		return err
	}
	tempName := temp.Name()
	defer func() { _ = os.Remove(tempName) }()
	if err := temp.Chmod(0o755); err != nil {
		_ = temp.Close()
		return err
	}
	if _, err := temp.Write(binary); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Sync(); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Close(); err != nil {
		return err
	}
	if err := snapshot(targetPath); err != nil {
		return err
	}
	if err := replaceFile(tempName, targetPath); err != nil {
		// The replacement failed: put the previous image back so the
		// installation is never left without a working binary.
		if restoreErr := restorePrevious(targetPath); restoreErr != nil {
			return fmt.Errorf("replace %s: %w (restoring the previous image failed: %v)", targetPath, err, restoreErr)
		}
		return fmt.Errorf("replace %s: %w", targetPath, err)
	}
	return nil
}

// maxArtifactBytes caps a downloaded release archive. The manifest publishes
// the size, and the download is refused as soon as it passes this bound rather
// than after the fact.
const maxArtifactBytes = int64(512 << 20)

// resolveArtifactURL builds the asset URL from the manifest URL's directory:
// https://host/repo/releases/download/v1.2.3/latest.json + name.
func resolveArtifactURL(manifestURL, name string) string {
	if manifestURL == "" || name == "" {
		return ""
	}
	base := manifestURL
	if idx := strings.LastIndex(base, "/"); idx > 0 {
		base = base[:idx+1]
	}
	return base + name
}

// snapshot copies the current binary to "<target>.previous" before replacing
// it. The copy is written through a temporary file and moved into place, so
// an interrupted update never leaves a half written snapshot behind. The mode
// of the running binary is preserved.
func snapshot(targetPath string) error {
	data, err := os.ReadFile(targetPath)
	if err != nil {
		if os.IsNotExist(err) {
			return nil
		}
		return err
	}
	mode := os.FileMode(0o755)
	if info, statErr := os.Stat(targetPath); statErr == nil {
		mode = info.Mode().Perm()
	}
	dir := filepath.Dir(targetPath)
	temp, err := os.CreateTemp(dir, ".omega-previous-*")
	if err != nil {
		return err
	}
	tempName := temp.Name()
	defer func() { _ = os.Remove(tempName) }()
	if err := temp.Chmod(mode); err != nil {
		_ = temp.Close()
		return err
	}
	if _, err := temp.Write(data); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Sync(); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Close(); err != nil {
		return err
	}
	return fsx.Replace(tempName, targetPath+".previous")
}

// restorePrevious puts the "<target>.previous" snapshot back over the target.
// It is the safety net for a failed replacement.
func restorePrevious(targetPath string) error {
	previous := targetPath + ".previous"
	data, err := os.ReadFile(previous)
	if err != nil {
		return err
	}
	mode := os.FileMode(0o755)
	if info, statErr := os.Stat(previous); statErr == nil {
		mode = info.Mode().Perm()
	}
	dir := filepath.Dir(targetPath)
	temp, err := os.CreateTemp(dir, ".omega-restore-*")
	if err != nil {
		return err
	}
	tempName := temp.Name()
	defer func() { _ = os.Remove(tempName) }()
	if err := temp.Chmod(mode); err != nil {
		_ = temp.Close()
		return err
	}
	if _, err := temp.Write(data); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Sync(); err != nil {
		_ = temp.Close()
		return err
	}
	if err := temp.Close(); err != nil {
		return err
	}
	return fsx.Replace(tempName, targetPath)
}

// extractBinary pulls "omega-auto-services" (or its .exe variant) out of a
// tar.gz or zip archive.
// extractBinaryFromFile reads the auto-services binary out of the downloaded
// archive at path. Reading from the file keeps the whole archive out of memory:
// only the member is held.
func extractBinaryFromFile(name, path string) ([]byte, error) {
	switch {
	case strings.HasSuffix(name, ".zip"):
		file, err := os.Open(path)
		if err != nil {
			return nil, err
		}
		defer func() { _ = file.Close() }()
		info, err := file.Stat()
		if err != nil {
			return nil, err
		}
		reader, err := zip.NewReader(file, info.Size())
		if err != nil {
			return nil, err
		}
		for _, file := range reader.File {
			if !isBinaryName(file.Name) {
				continue
			}
			handle, err := file.Open()
			if err != nil {
				return nil, err
			}
			defer func() { _ = handle.Close() }()
			return io.ReadAll(io.LimitReader(handle, 512<<20))
		}
	case strings.HasSuffix(name, ".tar.gz"), strings.HasSuffix(name, ".tgz"):
		file, err := os.Open(path)
		if err != nil {
			return nil, err
		}
		defer func() { _ = file.Close() }()
		gz, err := gzip.NewReader(file)
		if err != nil {
			return nil, err
		}
		defer func() { _ = gz.Close() }()
		tr := tar.NewReader(gz)
		for {
			header, err := tr.Next()
			if errors.Is(err, io.EOF) {
				break
			}
			if err != nil {
				return nil, err
			}
			if header.Typeflag == tar.TypeReg && isBinaryName(header.Name) {
				return io.ReadAll(io.LimitReader(tr, 512<<20))
			}
		}
	default:
		return nil, fmt.Errorf("unsupported archive format: %s", name)
	}
	return nil, errors.New("binary not found in archive")
}

// isBinaryName accepts the binary under any release naming scheme:
// "omega-auto-services", "omega-auto-services.exe" or the versioned archive
// member "omega-auto-services_1.2.3_linux_amd64".
func isBinaryName(name string) bool {
	base := strings.ToLower(filepath.Base(name))
	for _, suffix := range []string{".tar.gz", ".zip", ".sha256", ".txt", ".md", ".json"} {
		if strings.HasSuffix(base, suffix) {
			return false
		}
	}
	return strings.HasPrefix(base, "omega-auto-services")
}
