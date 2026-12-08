// Command release-manifest builds latest.json: the document the self-updater
// reads to decide whether a newer release exists and which archive to fetch.
package main

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"omega/internal/updater"
	"omega/internal/version"
)

func main() {
	dir := flag.String("dir", "", "directory containing the release archives")
	ver := flag.String("version", "", "release version")
	notes := flag.String("notes", "", "release notes")
	flag.Parse()
	if *dir == "" || *ver == "" {
		fmt.Fprintln(os.Stderr, "usage: release-manifest -dir <dir> -version <version> [-notes text]")
		os.Exit(2)
	}
	manifest := updater.Manifest{
		Version:     *ver,
		PublishedAt: time.Now().UTC().Format(time.RFC3339),
		Notes:       *notes,
		Platforms:   map[string]updater.Artifact{},
	}
	entries, err := os.ReadDir(*dir)
	if err != nil {
		fmt.Fprintf(os.Stderr, "read dir: %v\n", err)
		os.Exit(1)
	}
	var names []string
	for _, entry := range entries {
		if entry.IsDir() {
			continue
		}
		names = append(names, entry.Name())
	}
	sort.Strings(names)
	for _, name := range names {
		if name == "latest.json" || strings.HasSuffix(name, ".sha256") {
			continue
		}
		platform, ok := updater.PlatformFromArchive(name)
		if !ok {
			continue
		}
		info, statErr := os.Stat(filepath.Join(*dir, name))
		if statErr != nil {
			fmt.Fprintf(os.Stderr, "stat %s: %v\n", name, statErr)
			os.Exit(1)
		}
		data, readErr := os.ReadFile(filepath.Join(*dir, name))
		if readErr != nil {
			fmt.Fprintf(os.Stderr, "read %s: %v\n", name, readErr)
			os.Exit(1)
		}
		sum := sha256.Sum256(data)
		sumHex := hex.EncodeToString(sum[:])
		manifest.Platforms[platform] = updater.Artifact{
			Name:   name,
			SHA256: sumHex,
			Size:   info.Size(),
		}
		if err := os.WriteFile(filepath.Join(*dir, name+".sha256"), []byte(sumHex+"  "+name+"\n"), 0o644); err != nil {
			fmt.Fprintf(os.Stderr, "write checksum: %v\n", err)
			os.Exit(1)
		}
	}
	if len(manifest.Platforms) == 0 {
		fmt.Fprintln(os.Stderr, "no archives found")
		os.Exit(1)
	}
	manifest.BuiltBy = version.String()
	out, err := json.MarshalIndent(manifest, "", "  ")
	if err != nil {
		fmt.Fprintf(os.Stderr, "encode manifest: %v\n", err)
		os.Exit(1)
	}
	out = append(out, '\n')
	path := filepath.Join(*dir, "latest.json")
	if err := os.WriteFile(path, out, 0o644); err != nil {
		fmt.Fprintf(os.Stderr, "write manifest: %v\n", err)
		os.Exit(1)
	}
	fmt.Println(path)
}
