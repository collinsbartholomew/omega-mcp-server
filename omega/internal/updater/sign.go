package updater

// sign.go implements the release signature: an Ed25519 signature over a
// release file, in a format that carries the key id so a verifier can tell a
// signature made with a different key from one made with the right key over
// different bytes. Everything uses the Go standard library, so signing and
// verifying work on every platform the release targets without a gpg
// installation or a keyring to provision.
//
// The public key is pinned in the binary (or the settings) and the private key
// lives only where releases are built. A release whose signature does not
// verify is refused before it is applied.

import (
	"bytes"
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"fmt"
	"os"
	"strings"
)

// signaturePrefix starts every signature line, so a file that is not a
// signature is rejected on its first line rather than at verification time.
const signaturePrefix = "omega release signature v1\n"

// signingKeyIDLen is the number of bytes of the public key fingerprint the
// signature carries, enough to identify a key without being the whole key.
const signingKeyIDLen = 8

// GenerateSigningKey returns a fresh keypair. The public half is what the
// verifying tool pins; the private half must never leave the build host.
func GenerateSigningKey() (public, private []byte, err error) {
	seed := make([]byte, ed25519.SeedSize)
	if _, err := rand.Read(seed); err != nil {
		return nil, nil, err
	}
	key := ed25519.NewKeyFromSeed(seed)
	private = key
	public = key.Public().(ed25519.PublicKey)
	return public, private, nil
}

// SignFile signs the file at path and writes the signature at path + ".sig".
func SignFile(path string, privateKey []byte) error {
	body, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	signature, err := Sign(privateKey, body)
	if err != nil {
		return err
	}
	return os.WriteFile(path+".sig", signature, 0o644)
}

// Sign signs body and returns the detached signature file's bytes.
func Sign(privateKey []byte, body []byte) ([]byte, error) {
	if len(privateKey) != ed25519.PrivateKeySize {
		return nil, fmt.Errorf("private key is %d bytes, want %d", len(privateKey), ed25519.PrivateKeySize)
	}
	public := ed25519.PrivateKey(privateKey).Public().(ed25519.PublicKey)
	var out bytes.Buffer
	out.WriteString(signaturePrefix)
	fmt.Fprintf(&out, "key: %s\n", base64.StdEncoding.EncodeToString(keyID(public)))
	fmt.Fprintf(&out, "sig: %s\n", base64.StdEncoding.EncodeToString(ed25519.Sign(privateKey, body)))
	return out.Bytes(), nil
}

// VerifyFile checks the signature at path + ".sig" over the file at path
// against the pinned public key.
func VerifyFile(path string, publicKey []byte) error {
	body, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	signature, err := os.ReadFile(path + ".sig")
	if err != nil {
		return err
	}
	return VerifySignature(publicKey, body, signature)
}

// VerifySignature reports whether signature signs body with publicKey. A
// signature made with a different key fails even when it is well-formed, so a
// release re-signed by a third party does not pass.
func VerifySignature(publicKey []byte, body, signature []byte) error {
	key, err := normalizePublicKey(publicKey)
	if err != nil {
		return err
	}
	if !bytes.HasPrefix(signature, []byte(signaturePrefix)) {
		return fmt.Errorf("not an omega release signature")
	}
	keyLine, sigLine := "", ""
	for _, raw := range bytes.Split(signature, []byte("\n")) {
		line := string(bytes.TrimSpace(raw))
		switch {
		case strings.HasPrefix(line, "key: "):
			keyLine = strings.TrimPrefix(line, "key: ")
		case strings.HasPrefix(line, "sig: "):
			sigLine = strings.TrimPrefix(line, "sig: ")
		}
	}
	if keyLine == "" || sigLine == "" {
		return fmt.Errorf("signature is missing its key or signature line")
	}
	wantID, err := base64.StdEncoding.DecodeString(keyLine)
	if err != nil {
		return fmt.Errorf("signature key id is not base64: %w", err)
	}
	if !bytes.Equal(wantID, keyID(key)) {
		return fmt.Errorf("signature was made with a different key")
	}
	sig, err := base64.StdEncoding.DecodeString(sigLine)
	if err != nil {
		return fmt.Errorf("signature is not base64: %w", err)
	}
	if len(sig) != ed25519.SignatureSize {
		return fmt.Errorf("signature is %d bytes, want %d", len(sig), ed25519.SignatureSize)
	}
	if !ed25519.Verify(key, body, sig) {
		return fmt.Errorf("signature does not match this file")
	}
	return nil
}

// keyID is the short fingerprint a signature carries.
func keyID(public ed25519.PublicKey) []byte {
	sum := sha256.Sum256(public)
	return sum[:signingKeyIDLen]
}

// normalizePublicKey accepts a public key in either form it reaches the
// verifier in: raw key bytes (as GenerateSigningKey returns and the settings
// decode), or the base64 text `update keygen` prints and an operator saves to a
// file, which almost always carries a trailing newline. Whitespace is trimmed
// before deciding, so a key file that ends in "\n" verifies instead of
// failing with a byte count that looks like a corrupt key.
func normalizePublicKey(key []byte) ([]byte, error) {
	// Raw key bytes are never trimmed: a 32-byte key whose final byte happens
	// to be 0x0A would otherwise be shortened into a 31-byte "corrupt" key.
	// Only the base64 text form is trimmed of its newline.
	if len(key) == ed25519.PublicKeySize {
		return key, nil
	}
	trimmed := bytes.TrimSpace(key)
	if len(trimmed) == ed25519.PublicKeySize {
		return trimmed, nil
	}
	if decoded, err := base64.StdEncoding.DecodeString(string(trimmed)); err == nil && len(decoded) == ed25519.PublicKeySize {
		return decoded, nil
	}
	return nil, fmt.Errorf("public key is %d bytes, want %d", len(trimmed), ed25519.PublicKeySize)
}

// LoadSigningKey reads a private key written by `update keygen`.
func LoadSigningKey(path string) ([]byte, error) {
	body, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	return base64.StdEncoding.DecodeString(string(bytes.TrimSpace(body)))
}

// LoadPublicKey reads a public key file written by `update keygen`: base64
// text, optionally with a trailing newline.
func LoadPublicKey(path string) ([]byte, error) {
	body, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	key, err := normalizePublicKey(body)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	return key, nil
}
