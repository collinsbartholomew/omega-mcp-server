package updater

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestSignAndVerifyRoundTrip(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	body := []byte("release bytes")
	signature, err := Sign(private, body)
	if err != nil {
		t.Fatal(err)
	}
	if err := VerifySignature(public, body, signature); err != nil {
		t.Errorf("verify: %v", err)
	}
	if !bytes.HasPrefix(signature, []byte(signaturePrefix)) {
		t.Errorf("signature does not carry the prefix: %q", signature[:40])
	}
}

func TestVerifyRejectsWrongKeyAndWrongBytes(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	otherPublic, _, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	signature, err := Sign(private, []byte("bytes"))
	if err != nil {
		t.Fatal(err)
	}
	if err := VerifySignature(otherPublic, []byte("bytes"), signature); err == nil {
		t.Error("a signature from another key verified")
	}
	if err := VerifySignature(public, []byte("other bytes"), signature); err == nil {
		t.Error("a signature over different bytes verified")
	}
	if err := VerifySignature(public, []byte("bytes"), []byte("garbage")); err == nil {
		t.Error("a malformed signature verified")
	}
	if err := VerifySignature(public, []byte("bytes"), []byte("omega release signature v1\nkey: notbase64\nsig: notbase64\n")); err == nil {
		t.Error("a non-base64 signature verified")
	}
}

func TestSignAndVerifyFile(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "checksums.txt")
	if err := os.WriteFile(path, []byte("sum  file\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := SignFile(path, private); err != nil {
		t.Fatal(err)
	}
	if err := VerifyFile(path, public); err != nil {
		t.Errorf("verify file: %v", err)
	}
	// Editing the file invalidates the signature.
	if err := os.WriteFile(path, []byte("sum  other\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := VerifyFile(path, public); err == nil {
		t.Error("a modified file still verified")
	}
}

// A public key saved from `update keygen` output carries a trailing newline.
// The verifier must accept that file (and the base64 text it holds, and raw key
// bytes) so an operator pinning the key from a shell redirect does not get
// "public key is 45 bytes, want 32".
func TestVerifyFileAcceptsKeyFileWithTrailingNewline(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "omega_v1.4.0_linux_amd64.tar.gz")
	if err := os.WriteFile(path, []byte("release bytes"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := SignFile(path, private); err != nil {
		t.Fatal(err)
	}
	keyPath := filepath.Join(dir, "omega-public.key")
	if err := os.WriteFile(keyPath, append([]byte(base64Encode(public)), '\n'), 0o644); err != nil {
		t.Fatal(err)
	}
	loaded, err := LoadPublicKey(keyPath)
	if err != nil {
		t.Fatalf("LoadPublicKey: %v", err)
	}
	if err := VerifyFile(path, loaded); err != nil {
		t.Errorf("verify with the loaded key: %v", err)
	}
	// The key file's raw bytes (base64 text plus newline) also verify.
	raw, err := os.ReadFile(keyPath)
	if err != nil {
		t.Fatal(err)
	}
	if err := VerifyFile(path, raw); err != nil {
		t.Errorf("verify with the raw key file: %v", err)
	}
	// A key that is neither 32 bytes nor base64 of 32 bytes is still refused.
	if err := VerifySignature([]byte("not a key\n"), []byte("release bytes"), mustSign(t, private, []byte("release bytes"))); err == nil {
		t.Error("a garbage key verified")
	}
}

func mustSign(t *testing.T, private, body []byte) []byte {
	t.Helper()
	signature, err := Sign(private, body)
	if err != nil {
		t.Fatal(err)
	}
	return signature
}

func TestLoadSigningKey(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(t.TempDir(), "private.key")
	if err := os.WriteFile(path, []byte(base64Encode(private)), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := LoadSigningKey(path)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(loaded, private) {
		t.Fatal("the loaded key differs from the original")
	}
	if !bytes.Equal(public, loadedPublic(loaded)) {
		t.Error("the public key derived from the loaded key differs")
	}
}

// A release signed with the pinned key verifies; one signed with any other key
// or edited afterwards does not, and VerifyArtifact refuses before Apply can
// install it.
func TestVerifyArtifactWithSignature(t *testing.T) {
	public, private, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	body := []byte("release payload bytes")
	signature, err := Sign(private, body)
	if err != nil {
		t.Fatal(err)
	}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/artifact.tar.gz":
			w.Write(body)
		case "/artifact.tar.gz.sig":
			w.Write(signature)
		default:
			w.WriteHeader(http.StatusNotFound)
		}
	}))
	defer server.Close()
	sum := sha256.Sum256(body)
	artifact := Artifact{Name: "artifact.tar.gz", SHA256: hex.EncodeToString(sum[:])}
	got, err := VerifyArtifact(context.Background(), server.Client(), server.URL+"/latest.json",
		server.URL+"/artifact.tar.gz", artifact, public)
	if err != nil {
		t.Fatalf("verify: %v", err)
	}
	if string(got) != string(body) {
		t.Errorf("payload = %q", got)
	}
	// A checksum mismatch is refused before the signature is even fetched.
	bad := artifact
	bad.SHA256 = strings.Repeat("0", 64)
	if _, err := VerifyArtifact(context.Background(), server.Client(), server.URL+"/latest.json",
		server.URL+"/artifact.tar.gz", bad, public); err == nil {
		t.Error("a wrong checksum verified")
	}
	// A wrong key refuses even though the checksum and signature are valid.
	otherPublic, _, err := GenerateSigningKey()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := VerifyArtifact(context.Background(), server.Client(), server.URL+"/latest.json",
		server.URL+"/artifact.tar.gz", artifact, otherPublic); err == nil {
		t.Error("a release signed by another key verified")
	}
}

// A release token is a credential, and the manifest names hosts the operator
// never chose, so it must only ever travel to GitHub. A request to any other
// host goes out without it even when the environment carries the token.
func TestUpdateTokenOnlyGoesToGitHub(t *testing.T) {
	t.Setenv("OMEGA_UPDATE_TOKEN", "ghp_test_token")
	transport := updateTransport()
	var seen string
	recorder := &headerRecorder{onRoundTrip: func(req *http.Request) {
		seen = req.Header.Get("Authorization")
	}}
	wrapped := &tokenTransport{base: recorder, token: "ghp_test_token"}
	_ = transport
	githubReq, _ := http.NewRequest(http.MethodGet, "https://github.com/owner/repo/releases/latest/download/latest.json", nil)
	otherReq, _ := http.NewRequest(http.MethodGet, "https://mirror.example.com/latest.json", nil)
	if _, err := wrapped.RoundTrip(githubReq); err != nil {
		t.Fatal(err)
	}
	if seen != "token ghp_test_token" {
		t.Errorf("github.com request carried %q, want the token", seen)
	}
	seen = ""
	if _, err := wrapped.RoundTrip(otherReq); err != nil {
		t.Fatal(err)
	}
	if seen != "" {
		t.Errorf("a non-GitHub request carried the token: %q", seen)
	}
}

type headerRecorder struct {
	onRoundTrip func(*http.Request)
}

func (h *headerRecorder) RoundTrip(req *http.Request) (*http.Response, error) {
	h.onRoundTrip(req)
	return &http.Response{StatusCode: http.StatusOK, Body: http.NoBody, Header: http.Header{}, Request: req}, nil
}
