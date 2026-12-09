package updater

// verify.go checks a downloaded artifact before it is installed. The checksum
// proves the bytes are the bytes the release named; the signature, when the
// release publishes one, proves the release came from whoever holds the pinned
// key. A checksum alone cannot tell those apart, because both live at the
// same URL.

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"io"
	"net/http"
	"strings"
)

// VerifyArtifact downloads the artifact, verifies it, and returns its bytes so
// the caller can install them without a second read.
func VerifyArtifact(ctx context.Context, client *http.Client, manifestURL, url string, artifact Artifact, publicKey []byte) ([]byte, error) {
	if client == nil {
		client = HTTPClient()
	}
	if err := requireHTTPS(url, "artifact"); err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	resp, err := client.Do(req)
	if err != nil {
		return nil, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("download %s: HTTP %d", artifact.Name, resp.StatusCode)
	}
	payload, err := io.ReadAll(io.LimitReader(resp.Body, 512<<20))
	if err != nil {
		return nil, err
	}
	if err := checkSHA256(payload, artifact); err != nil {
		return nil, err
	}
	if len(publicKey) > 0 {
		signature, err := FetchBytes(ctx, client, resolveArtifactURL(manifestURL, artifactSignatureName(artifact)))
		if err != nil {
			return nil, fmt.Errorf("fetching the release signature: %w", err)
		}
		if err := VerifySignature(publicKey, payload, signature); err != nil {
			return nil, fmt.Errorf("release signature: %w", err)
		}
	}
	return payload, nil
}

// artifactSignatureName is the signature file published next to the artifact.
func artifactSignatureName(artifact Artifact) string {
	if name := strings.TrimSpace(artifact.SignatureURL); name != "" {
		return name
	}
	return artifact.Name + ".sig"
}

// FetchBytes downloads a URL and returns its body.
func FetchBytes(ctx context.Context, client *http.Client, url string) ([]byte, error) {
	if err := requireHTTPS(url, "signature"); err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	resp, err := client.Do(req)
	if err != nil {
		return nil, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("download %s: HTTP %d", url, resp.StatusCode)
	}
	return io.ReadAll(io.LimitReader(resp.Body, 1<<20))
}

// checkSHA256 compares the artifact against the digest the manifest names.
func checkSHA256(body []byte, artifact Artifact) error {
	want := strings.ToLower(strings.TrimSpace(artifact.SHA256))
	if want == "" {
		return fmt.Errorf("the manifest names no checksum for %s", artifact.Name)
	}
	got := sha256Hex(body)
	if got != want {
		return fmt.Errorf("checksum mismatch for %s: have %s, want %s", artifact.Name, got, want)
	}
	return nil
}

// sha256Hex is the hex digest of body.
func sha256Hex(body []byte) string {
	sum := sha256.Sum256(body)
	return hex.EncodeToString(sum[:])
}

// verifyArtifactSignature verifies an already-downloaded artifact, which is
// what Apply uses after its own download.
func verifyArtifactSignature(ctx context.Context, client *http.Client, manifestURL string, artifact Artifact, payload, publicKey []byte) error {
	signature, err := FetchBytes(ctx, client, resolveArtifactURL(manifestURL, artifactSignatureName(artifact)))
	if err != nil {
		return fmt.Errorf("fetching the release signature: %w", err)
	}
	if err := VerifySignature(publicKey, payload, signature); err != nil {
		return fmt.Errorf("release signature: %w", err)
	}
	return nil
}
