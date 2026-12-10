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
	"os"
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
	// SignatureURL is where the artifact's detached signature lives, relative
	// to the manifest when it is not absolute. A release that publishes a
	// signature is verified with the pinned key before the artifact is
	// applied; one that does not is refused when the operator requires
	// signatures.
	SignatureURL string `json:"signature_url,omitempty"`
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
	return &http.Client{Timeout: 2 * time.Minute, Transport: updateTransport()}
}

// updateTransport sends a GitHub token when the private repository needs one.
// The token is read from OMEGA_UPDATE_TOKEN (or the GitHub Actions default);
// without it a public repository still works, a private one 404s.
//
// The token is only ever sent to GitHub. The manifest URL is operator-set but
// the artifact and signature URLs come from the manifest document, so an
// unrestricted transport would hand a GitHub token to whatever host a
// compromised or mistaken manifest named.
func updateTransport() http.RoundTripper {
	token := strings.TrimSpace(os.Getenv("OMEGA_UPDATE_TOKEN"))
	if token == "" {
		token = strings.TrimSpace(os.Getenv("GH_TOKEN"))
	}
	if token == "" {
		return http.DefaultTransport
	}
	return &tokenTransport{base: http.DefaultTransport, token: token}
}

// gitHubHosts are the only hosts a release token is ever sent to.
var gitHubHosts = map[string]bool{
	"github.com":                           true,
	"api.github.com":                       true,
	"raw.githubusercontent.com":            true,
	"objects.githubusercontent.com":        true,
	"release-assets.githubusercontent.com": true,
}

type tokenTransport struct {
	base  http.RoundTripper
	token string
}

func (t *tokenTransport) RoundTrip(req *http.Request) (*http.Response, error) {
	if !gitHubHosts[strings.ToLower(req.URL.Hostname())] {
		return t.base.RoundTrip(req)
	}
	clone := req.Clone(req.Context())
	clone.Header.Set("Authorization", "token "+t.token)
	return t.base.RoundTrip(clone)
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
	// A private repository does not serve the browser download URL
	// (releases/latest/download/...) anonymously, so the updater first asks
	// the GitHub API for the release and fetches the manifest asset from it.
	// A public repository needs no token and still works.
	if apiURL, ok := githubLatestAssetURL(rawURL); ok {
		if body, err := fetchGitHubAsset(ctx, client, apiURL); err == nil && len(body) > 0 {
			var manifest Manifest
			if json.Unmarshal(body, &manifest) == nil && manifest.Version != "" && len(manifest.Platforms) > 0 {
				// The artifacts still download from the release page; only the
				// manifest itself came through the API.
				manifest.artifactBase = assetBase(rawURL)
				manifest.Platforms = withArtifactBase(manifest.Platforms, manifest.artifactBase)
				return manifest, nil
			}
		}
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

// githubLatestAssetURL maps a GitHub release download URL onto the API asset
// URL of the same file, authenticating with the configured token.
func githubLatestAssetURL(rawURL string) (string, bool) {
	parsed, err := url.Parse(rawURL)
	if err != nil || parsed.Host != "github.com" {
		return "", false
	}
	parts := strings.Split(strings.Trim(parsed.Path, "/"), "/")
	if len(parts) < 5 || parts[2] != "releases" || parts[3] != "latest" || parts[4] != "download" || len(parts) < 6 {
		return "", false
	}
	return "https://api.github.com/repos/" + parts[0] + "/" + parts[1] + "/releases/latest", true
}

// fetchGitHubAsset downloads the named asset from a GitHub release through the
// API (private repositories require the token on every request).
func fetchGitHubAsset(ctx context.Context, client *http.Client, apiURL string) ([]byte, error) {
	releaseReq, err := http.NewRequestWithContext(ctx, http.MethodGet, apiURL, nil)
	if err != nil {
		return nil, err
	}
	releaseReq.Header.Set("Accept", "application/vnd.github+json")
	releaseResp, err := client.Do(releaseReq)
	if err != nil {
		return nil, err
	}
	defer func() { _ = releaseResp.Body.Close() }()
	if releaseResp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("release request: HTTP %d", releaseResp.StatusCode)
	}
	var release struct {
		Assets []struct {
			Name string `json:"name"`
			URL  string `json:"url"`
		} `json:"assets"`
		TagName string `json:"tag_name"`
	}
	if err := json.NewDecoder(io.LimitReader(releaseResp.Body, 4<<20)).Decode(&release); err != nil {
		return nil, err
	}
	for _, asset := range release.Assets {
		if asset.Name != "latest.json" {
			continue
		}
		assetReq, err := http.NewRequestWithContext(ctx, http.MethodGet, asset.URL, nil)
		if err != nil {
			return nil, err
		}
		assetReq.Header.Set("Accept", "application/octet-stream")
		assetResp, err := client.Do(assetReq)
		if err != nil {
			return nil, err
		}
		defer func() { _ = assetResp.Body.Close() }()
		if assetResp.StatusCode != http.StatusOK {
			return nil, fmt.Errorf("asset request: HTTP %d", assetResp.StatusCode)
		}
		return io.ReadAll(io.LimitReader(assetResp.Body, 8<<20))
	}
	return nil, fmt.Errorf("latest.json asset not found in release %s", release.TagName)
}
