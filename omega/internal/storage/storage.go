package storage

import (
	"context"
	"fmt"
	"io"
	"mime"
	"net/url"
	"path"
	"strings"
	"time"

	"github.com/minio/minio-go/v7"
	"github.com/minio/minio-go/v7/pkg/credentials"
)

type Storage interface {
	Upload(ctx context.Context, bucket, objectKey string, reader io.Reader, size int64, contentType string) (string, error)
	Download(ctx context.Context, bucket, objectKey string) (io.ReadCloser, error)
	Delete(ctx context.Context, bucket, objectKey string) error
	GetURL(ctx context.Context, bucket, objectKey string, expiry time.Duration) (string, error)
	Exists(ctx context.Context, bucket, objectKey string) (bool, error)
	List(ctx context.Context, bucket, prefix string, recursive bool) ([]ObjectInfo, error)
}

type ObjectInfo struct {
	Key          string    `json:"key"`
	Size         int64     `json:"size"`
	ContentType  string    `json:"content_type"`
	LastModified time.Time `json:"last_modified"`
	ETag         string    `json:"etag"`
}

type S3Storage struct {
	client *minio.Client
	bucket string
	region string
	useSSL bool
}

type Config struct {
	Endpoint        string
	AccessKeyID     string
	SecretAccessKey string
	Bucket          string
	Region          string
	UseSSL          bool
}

func NewS3Storage(cfg Config) (*S3Storage, error) {
	creds := credentials.NewStaticV2(cfg.AccessKeyID, cfg.SecretAccessKey, "")
	client, err := minio.New(cfg.Endpoint, &minio.Options{
		Creds:  creds,
		Secure: cfg.UseSSL,
	})
	if err != nil {
		return nil, fmt.Errorf("creating minio client: %w", err)
	}

	return &S3Storage{
		client: client,
		bucket: cfg.Bucket,
		region: cfg.Region,
		useSSL: cfg.UseSSL,
	}, nil
}

func (s *S3Storage) Upload(ctx context.Context, bucket, objectKey string, reader io.Reader, size int64, contentType string) (string, error) {
	if contentType == "" {
		contentType = "application/octet-stream"
	}

	_, err := s.client.PutObject(ctx, bucket, objectKey, reader, size, minio.PutObjectOptions{
		ContentType: contentType,
	})
	if err != nil {
		return "", fmt.Errorf("uploading object %s: %w", objectKey, err)
	}

	return fmt.Sprintf("%s/%s/%s", s.endpoint(), bucket, objectKey), nil
}

func (s *S3Storage) Download(ctx context.Context, bucket, objectKey string) (io.ReadCloser, error) {
	obj, err := s.client.GetObject(ctx, bucket, objectKey, minio.GetObjectOptions{})
	if err != nil {
		return nil, fmt.Errorf("downloading object %s: %w", objectKey, err)
	}
	return obj, nil
}

func (s *S3Storage) Delete(ctx context.Context, bucket, objectKey string) error {
	err := s.client.RemoveObject(ctx, bucket, objectKey, minio.RemoveObjectOptions{})
	if err != nil {
		return fmt.Errorf("deleting object %s: %w", objectKey, err)
	}
	return nil
}

func (s *S3Storage) GetURL(ctx context.Context, bucket, objectKey string, expiry time.Duration) (string, error) {
	reqParams := make(url.Values)
	presignedURL, err := s.client.PresignedGetObject(ctx, bucket, objectKey, expiry, reqParams)
	if err != nil {
		return "", fmt.Errorf("generating presigned URL: %w", err)
	}
	return presignedURL.String(), nil
}

func (s *S3Storage) Exists(ctx context.Context, bucket, objectKey string) (bool, error) {
	_, err := s.client.StatObject(ctx, bucket, objectKey, minio.StatObjectOptions{})
	if err != nil {
		return false, nil
	}
	return true, nil
}

func (s *S3Storage) List(ctx context.Context, bucket, prefix string, recursive bool) ([]ObjectInfo, error) {
	objectCh := s.client.ListObjects(ctx, bucket, minio.ListObjectsOptions{
		Prefix:    prefix,
		Recursive: recursive,
	})

	var objects []ObjectInfo
	for obj := range objectCh {
		if obj.Err != nil {
			return nil, fmt.Errorf("listing objects: %w", obj.Err)
		}
		contentType := mime.TypeByExtension(path.Ext(obj.Key))
		objects = append(objects, ObjectInfo{
			Key:          obj.Key,
			Size:         obj.Size,
			ContentType:  contentType,
			LastModified: obj.LastModified,
			ETag:         obj.ETag,
		})
	}
	return objects, nil
}

func (s *S3Storage) endpoint() string {
	scheme := "http"
	if s.useSSL {
		scheme = "https"
	}
	return fmt.Sprintf("%s://%s", scheme, s.client.EndpointURL().Host)
}

// AssetStorage wraps S3Storage with Omega-specific asset paths
type AssetStorage struct {
	storage Storage
	bucket  string
}

func NewAssetStorage(storage Storage, bucket string) *AssetStorage {
	return &AssetStorage{
		storage: storage,
		bucket:  bucket,
	}
}

func (a *AssetStorage) AssetPath(assetType, assetID string) string {
	return fmt.Sprintf("assets/%s/%s", assetType, assetID)
}

func (a *AssetStorage) UploadAsset(ctx context.Context, assetType, assetID string, reader io.Reader, size int64, contentType string) (string, error) {
	key := a.AssetPath(assetType, assetID)
	return a.storage.Upload(ctx, a.bucket, key, reader, size, contentType)
}

func (a *AssetStorage) DownloadAsset(ctx context.Context, assetType, assetID string) (io.ReadCloser, error) {
	key := a.AssetPath(assetType, assetID)
	return a.storage.Download(ctx, a.bucket, key)
}

func (a *AssetStorage) DeleteAsset(ctx context.Context, assetType, assetID string) error {
	key := a.AssetPath(assetType, assetID)
	return a.storage.Delete(ctx, a.bucket, key)
}

func (a *AssetStorage) AssetURL(ctx context.Context, assetType, assetID string, expiry time.Duration) (string, error) {
	key := a.AssetPath(assetType, assetID)
	return a.storage.GetURL(ctx, a.bucket, key, expiry)
}

func (a *AssetStorage) AssetExists(ctx context.Context, assetType, assetID string) (bool, error) {
	key := a.AssetPath(assetType, assetID)
	return a.storage.Exists(ctx, a.bucket, key)
}

func ContentTypeForExtension(ext string) string {
	switch strings.ToLower(ext) {
	case ".png":
		return "image/png"
	case ".jpg", ".jpeg":
		return "image/jpeg"
	case ".webp":
		return "image/webp"
	case ".mp4":
		return "video/mp4"
	case ".webm":
		return "video/webm"
	case ".wav":
		return "audio/wav"
	case ".mp3":
		return "audio/mpeg"
	case ".ogg":
		return "audio/ogg"
	case ".glb":
		return "model/gltf-binary"
	case ".gltf":
		return "model/gltf+json"
	default:
		return "application/octet-stream"
	}
}
