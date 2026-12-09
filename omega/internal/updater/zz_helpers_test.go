package updater

import (
	"crypto/ed25519"
	"encoding/base64"
)

func base64Encode(key []byte) string {
	return base64.StdEncoding.EncodeToString(key)
}

func loadedPrivate(keyBytes []byte) ed25519.PrivateKey {
	return ed25519.PrivateKey(keyBytes)
}

func loadedPublic(keyBytes []byte) []byte {
	return ed25519.PrivateKey(keyBytes).Public().(ed25519.PublicKey)
}
