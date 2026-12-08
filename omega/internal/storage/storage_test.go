package storage

import (
	"bytes"
	"context"
	"errors"
	"io"
	"strings"
	"testing"
	"time"
)

type fakeStorage struct {
	objects map[string][]byte
}

var errNotFound = errors.New("not found")

func (f *fakeStorage) Upload(ctx context.Context, bucket, objectKey string, reader io.Reader, size int64, contentType string) (string, error) {
	data, err := io.ReadAll(reader)
	if err != nil {
		return "", err
	}
	f.objects[objectKey] = data
	return objectKey, nil
}

func (f *fakeStorage) Download(ctx context.Context, bucket, objectKey string) (io.ReadCloser, error) {
	data, ok := f.objects[objectKey]
	if !ok {
		return nil, errNotFound
	}
	return io.NopCloser(bytes.NewReader(data)), nil
}

func (f *fakeStorage) Delete(ctx context.Context, bucket, objectKey string) error {
	delete(f.objects, objectKey)
	return nil
}

func (f *fakeStorage) GetURL(ctx context.Context, bucket, objectKey string, expiry time.Duration) (string, error) {
	return "http://fake/" + objectKey, nil
}

func (f *fakeStorage) Exists(ctx context.Context, bucket, objectKey string) (bool, error) {
	_, ok := f.objects[objectKey]
	return ok, nil
}

func (f *fakeStorage) List(ctx context.Context, bucket, prefix string, recursive bool) ([]ObjectInfo, error) {
	var result []ObjectInfo
	for k := range f.objects {
		if strings.HasPrefix(k, prefix) {
			result = append(result, ObjectInfo{Key: k})
		}
	}
	return result, nil
}

func TestAssetStorageUploadDownload(t *testing.T) {
	fake := &fakeStorage{objects: make(map[string][]byte)}
	assetStore := NewAssetStorage(fake, "omega-assets")

	ctx := context.Background()
	data := []byte("test image data")
	contentType := "image/png"

	url, err := assetStore.UploadAsset(ctx, "images", "test-asset-1", bytes.NewReader(data), int64(len(data)), contentType)
	if err != nil {
		t.Fatalf("UploadAsset failed: %v", err)
	}
	if url == "" {
		t.Error("expected non-empty URL from UploadAsset")
	}

	// Verify download
	reader, err := assetStore.DownloadAsset(ctx, "images", "test-asset-1")
	if err != nil {
		t.Fatalf("DownloadAsset failed: %v", err)
	}
	defer reader.Close()

	downloaded, err := io.ReadAll(reader)
	if err != nil {
		t.Fatalf("reading downloaded data: %v", err)
	}
	if string(downloaded) != string(data) {
		t.Error("downloaded data does not match uploaded data")
	}

	// Verify exists
	exists, err := assetStore.AssetExists(ctx, "images", "test-asset-1")
	if err != nil {
		t.Fatalf("AssetExists failed: %v", err)
	}
	if !exists {
		t.Error("expected asset to exist")
	}

	// Verify delete
	if err := assetStore.DeleteAsset(ctx, "images", "test-asset-1"); err != nil {
		t.Fatalf("DeleteAsset failed: %v", err)
	}

	exists, err = assetStore.AssetExists(ctx, "images", "test-asset-1")
	if err != nil {
		t.Fatalf("AssetExists after delete failed: %v", err)
	}
	if exists {
		t.Error("expected asset to not exist after delete")
	}
}

func TestContentTypeForExtension(t *testing.T) {
	tests := []struct {
		ext  string
		want string
	}{
		{".png", "image/png"},
		{".jpg", "image/jpeg"},
		{".mp4", "video/mp4"},
		{".wav", "audio/wav"},
		{".glb", "model/gltf-binary"},
		{".xyz", "application/octet-stream"},
	}

	for _, tt := range tests {
		if got := ContentTypeForExtension(tt.ext); got != tt.want {
			t.Errorf("ContentTypeForExtension(%q) = %q, want %q", tt.ext, got, tt.want)
		}
	}
}
