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
