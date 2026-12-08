// Package updater implements self-update: check a release manifest, download
// the platform archive, verify its checksum and replace the running binary,
// then re-exec without a service interruption.
package updater

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"time"
)

// Manifest is the document a release publishes as latest.json. The updater
// also understands the GitHub "latest release" API shape, so a repository can
// either expose latest.json as a release asset or be queried through the API.
// ArtifactBase is the directory the manifest's archives live in. It is set
// when the manifest was fetched from a GitHub release asset so
// resolveArtifactURL builds real download URLs.
type Manifest struct {
	Version      string              `json:"version"`
	PublishedAt  string              `json:"published_at,omitempty"`
	Notes        string              `json:"notes,omitempty"`
	BuiltBy      string              `json:"built_by,omitempty"`
	Platforms    map[string]Artifact `json:"platforms"`
	artifactBase string              `json:"-"`
}

// assetBase returns the directory part of a release asset URL.
func assetBase(url string) string {
	if idx := strings.LastIndex(url, "/"); idx > 0 {
		return url[:idx+1]
	}
	return url
}

func withArtifactBase(platforms map[string]Artifact, base string) map[string]Artifact {
	if base == "" {
		return platforms
	}
	out := make(map[string]Artifact, len(platforms))
	for key, artifact := range platforms {
		if artifact.URL == "" {
			artifact.URL = base + artifact.Name
		}
		out[key] = artifact
	}
	return out
}

// Artifact describes one platform archive. SHA256 is required unless checksum
// verification is explicitly disabled.
type Artifact struct {
	Name   string `json:"name"`
	SHA256 string `json:"sha256"`
	Size   int64  `json:"size,omitempty"`
	URL    string `json:"url,omitempty"`
}

// Update is the outcome of a check.
type Update struct {
	Available bool
	Current   string
	Remote    Manifest
	Artifact  Artifact
	Platform  string
}

var archivePattern = regexp.MustCompile(`_(linux|darwin|windows)_(amd64|arm64)\.(tar\.gz|zip)$`)

// PlatformFromArchive maps an archive file name to "goos-goarch".
func PlatformFromArchive(name string) (string, bool) {
	match := archivePattern.FindStringSubmatch(name)
	if match == nil {
		return "", false
	}
	return match[1] + "-" + match[2], true
}

// HTTPClient is the default client: bounded so a stuck update server can never
// hang the daemon.
func HTTPClient() *http.Client {
	return &http.Client{Timeout: 2 * time.Minute}
}

// FetchManifest downloads and normalizes a manifest. url may point at a
// latest.json asset or at a GitHub releases API "latest" endpoint.
//
// The URL must use https:// (http:// is accepted for loopback hosts only, so
// a test server can serve a manifest locally): the manifest decides which
// binary is downloaded and executed, so it must not travel in the clear.
func FetchManifest(ctx context.Context, client *http.Client, rawURL string, allowPrerelease bool) (Manifest, error) {
	if client == nil {
		client = HTTPClient()
	}
	if err := requireHTTPS(rawURL, "manifest"); err != nil {
		return Manifest{}, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, rawURL, nil)
	if err != nil {
		return Manifest{}, err
	}
	req.Header.Set("Accept", "application/vnd.github+json")
	resp, err := client.Do(req)
	if err != nil {
		return Manifest{}, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return Manifest{}, fmt.Errorf("manifest request: HTTP %d", resp.StatusCode)
	}
	body, err := io.ReadAll(io.LimitReader(resp.Body, 8<<20))
	if err != nil {
		return Manifest{}, err
	}

	// The final URL is the one that served the manifest: a redirect (the
	// GitHub "latest/download" link) points at the directory the release
	// assets really live in.
	finalURL := rawURL
	if resp.Request != nil && resp.Request.URL != nil {
		finalURL = resp.Request.URL.String()
	}

	// Generic manifest first.
	var manifest Manifest
	if err := json.Unmarshal(body, &manifest); err == nil && manifest.Version != "" && len(manifest.Platforms) > 0 {
		// Every artifact gets an absolute URL, so the updater downloads
		// exactly what the manifest names, whichever host served it.
		manifest.artifactBase = assetBase(finalURL)
		manifest.Platforms = withArtifactBase(manifest.Platforms, manifest.artifactBase)
		return manifest, nil
	}

	// GitHub releases API: pick the latest.json asset and follow it.
	var release struct {
		TagName    string `json:"tag_name"`
		Prerelease bool   `json:"prerelease"`
		Body       string `json:"body"`
		Assets     []struct {
			Name        string `json:"name"`
			Size        int64  `json:"size"`
			DownloadURL string `json:"browser_download_url"`
		} `json:"assets"`
	}
	if err := json.Unmarshal(body, &release); err != nil || release.TagName == "" {
		return Manifest{}, errors.New("response is neither a release manifest nor a GitHub release")
	}
	if release.Prerelease && !allowPrerelease {
		return Manifest{}, errors.New("latest release is a prerelease and prereleases are disabled")
	}
	for _, asset := range release.Assets {
		if asset.Name != "latest.json" {
			continue
		}
		if err := requireHTTPS(asset.DownloadURL, "manifest"); err != nil {
			return Manifest{}, err
		}
		manifest, err := FetchManifest(ctx, client, asset.DownloadURL, allowPrerelease)
		if err != nil {
			return Manifest{}, err
		}
		// Remember the asset's directory so Apply can resolve per-platform
		// archives against the real release assets, not the API host.
		manifest.artifactBase = assetBase(asset.DownloadURL)
		manifest.Platforms = withArtifactBase(manifest.Platforms, manifest.artifactBase)
		return manifest, nil
	}
	return Manifest{}, errors.New("release has no latest.json asset")
}

// requireHTTPS rejects a URL that is not https://. http:// is accepted only
// for loopback hosts, so a local test server can serve a manifest.
func requireHTTPS(raw, what string) error {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		return fmt.Errorf("%s URL must not be empty", what)
	}
	parsed, err := url.Parse(trimmed)
	if err != nil {
		return fmt.Errorf("%s URL is not valid: %w", what, err)
	}
	switch strings.ToLower(parsed.Scheme) {
	case "https":
		return nil
	case "http":
		if isLoopbackHost(parsed.Hostname()) {
			return nil
		}
	}
	return fmt.Errorf("%s URL must use https: %s", what, trimmed)
}

// isLoopbackHost reports whether the host names the loopback interface.
func isLoopbackHost(host string) bool {
	switch strings.ToLower(strings.TrimSpace(host)) {
	case "127.0.0.1", "::1", "localhost":
		return true
	}
	return false
}

// Check compares the running version with the manifest and resolves the
// archive for this platform.
func Check(ctx context.Context, client *http.Client, url, currentVersion string, allowPrerelease bool) (Update, error) {
	remote, err := FetchManifest(ctx, client, url, allowPrerelease)
	if err != nil {
		return Update{}, err
	}
	platform := platformName()
	artifact, ok := remote.Platforms[platform]
	if !ok {
		return Update{Current: currentVersion, Remote: remote, Platform: platform},
			fmt.Errorf("release %s has no artifact for %s", remote.Version, platform)
	}
	available := CompareVersions(remote.Version, currentVersion) > 0
	return Update{
		Available: available,
		Current:   currentVersion,
		Remote:    remote,
		Artifact:  artifact,
		Platform:  platform,
	}, nil
}

// CompareVersions compares dotted numeric versions (an optional leading "v"
// and pre-release suffix are accepted). It returns >0 when a is newer than b.
func CompareVersions(a, b string) int {
	parse := func(v string) ([]int, string) {
		v = strings.TrimSpace(v)
		v = strings.TrimPrefix(v, "v")
		pre := ""
		if idx := strings.IndexAny(v, "-+"); idx >= 0 {
			pre = v[idx+1:]
			v = v[:idx]
		}
		parts := strings.Split(v, ".")
		nums := make([]int, len(parts))
		for i, part := range parts {
			n, _ := strconv.Atoi(strings.TrimSpace(part))
			nums[i] = n
		}
		return nums, pre
	}
	aNums, aPre := parse(a)
	bNums, bPre := parse(b)
	for i := 0; i < len(aNums) || i < len(bNums); i++ {
		var av, bv int
		if i < len(aNums) {
			av = aNums[i]
		}
		if i < len(bNums) {
			bv = bNums[i]
		}
		if av != bv {
			if av > bv {
				return 1
			}
			return -1
		}
	}
	// A release outranks a prerelease of the same number.
	switch {
	case aPre == "" && bPre != "":
		return 1
	case aPre != "" && bPre == "":
		return -1
	case aPre > bPre:
		return 1
	case aPre < bPre:
		return -1
	}
	return 0
}
