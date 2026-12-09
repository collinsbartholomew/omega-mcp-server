package packaging

import (
	"crypto/sha256"
	"fmt"
	"io"
	"os"
)

// FileSHA256 is the digest a release artifact is verified by.
func FileSHA256(path string) (string, error) {
	f, err := os.Open(path)
	if err != nil {
		return "", err
	}
	defer f.Close()
	h := sha256.New()
	if _, err := io.Copy(h, f); err != nil {
		return "", err
	}
	return fmt.Sprintf("%x", h.Sum(nil)), nil
}
