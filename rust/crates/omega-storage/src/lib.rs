//! Rust port of Go package `omega/internal/storage` (storage.go).
//!
//! Defines the `Storage` trait (Upload, Download, Delete, GetURL, Exists, List),
//! `ObjectInfo`, a local-filesystem backend (`LocalStorage`), the `AssetStorage`
//! path-wrapper, and `content_type_for_extension`.
//!
//! ## Seam documentation
//!
//! The Go `S3Storage` is backed by minio-go (S3-compatible). The Rust port
//! provides `LocalStorage` (filesystem-backed) instead, since an S3 client
//! would require an HTTP client + SigV4 signing which are out of scope for
//! std-only. The `Storage` trait is designed so an S3 backend can be added
//! later behind the same interface.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

// ---------------------------------------------------------------------------
// Storage trait
// ---------------------------------------------------------------------------

/// Error type for storage operations.
#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    NotFound,
    Other(String),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageError::Io(e) => write!(f, "I/O error: {e}"),
            StorageError::NotFound => write!(f, "object not found"),
            StorageError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for StorageError {}

impl From<io::Error> for StorageError {
    fn from(e: io::Error) -> Self {
        StorageError::Io(e)
    }
}

/// Result type for storage operations.
pub type StorageResult<T> = Result<T, StorageError>;

/// Metadata for a stored object.
#[derive(Debug, Clone)]
pub struct ObjectInfo {
    pub key: String,
    pub size: i64,
    pub content_type: String,
    pub last_modified: SystemTime,
    pub etag: String,
}

/// The Storage trait: upload, download, delete, URL, existence, listing.
pub trait Storage {
    /// Upload an object. Returns the object's URL.
    fn upload(
        &self,
        bucket: &str,
        object_key: &str,
        reader: &mut dyn Read,
        size: i64,
        content_type: &str,
    ) -> StorageResult<String>;

    /// Download an object as a read stream.
    fn download(&self, bucket: &str, object_key: &str) -> StorageResult<Box<dyn Read>>;

    /// Delete an object.
    fn delete(&self, bucket: &str, object_key: &str) -> StorageResult<()>;

    /// Generate a URL for the object (expiry in seconds).
    fn get_url(&self, bucket: &str, object_key: &str, expiry_secs: u64) -> StorageResult<String>;

    /// Check whether an object exists.
    fn exists(&self, bucket: &str, object_key: &str) -> StorageResult<bool>;

    /// List objects under a prefix.
    fn list(&self, bucket: &str, prefix: &str, recursive: bool) -> StorageResult<Vec<ObjectInfo>>;
}

// ---------------------------------------------------------------------------
// LocalStorage: filesystem-backed storage
// ---------------------------------------------------------------------------

/// Configuration for LocalStorage.
#[derive(Debug, Clone)]
pub struct LocalConfig {
    pub root: PathBuf,
}

impl LocalConfig {
    pub fn new<P: Into<PathBuf>>(root: P) -> Self {
        LocalConfig { root: root.into() }
    }
}

/// Filesystem-backed storage. Objects are stored at
/// `<root>/<bucket>/<object_key>`.
pub struct LocalStorage {
    cfg: LocalConfig,
}

impl LocalStorage {
    pub fn new(cfg: LocalConfig) -> Self {
        // Ensure the root directory exists.
        let _ = fs::create_dir_all(&cfg.root);
        LocalStorage { cfg }
    }

    /// Full filesystem path for an object.
    fn object_path(&self, bucket: &str, object_key: &str) -> PathBuf {
        self.cfg.root.join(bucket).join(object_key)
    }

    /// Full filesystem path for a bucket directory.
    fn bucket_path(&self, bucket: &str) -> PathBuf {
        self.cfg.root.join(bucket)
    }
}

impl Storage for LocalStorage {
    fn upload(
        &self,
        bucket: &str,
        object_key: &str,
        reader: &mut dyn Read,
        _size: i64,
        _content_type: &str,
    ) -> StorageResult<String> {
        let path = self.object_path(bucket, object_key);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(path)?;
        let mut buffer = [0u8; 8192];
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])?;
        }
        Ok(format!("/{bucket}/{object_key}"))
    }

    fn download(&self, bucket: &str, object_key: &str) -> StorageResult<Box<dyn Read>> {
        let path = self.object_path(bucket, object_key);
        let file = File::open(path).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                StorageError::NotFound
            } else {
                StorageError::Io(e)
            }
        })?;
        Ok(Box::new(file))
    }

    fn delete(&self, bucket: &str, object_key: &str) -> StorageResult<()> {
        let path = self.object_path(bucket, object_key);
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(StorageError::Io(e)),
        }
    }

    fn get_url(&self, bucket: &str, object_key: &str, _expiry_secs: u64) -> StorageResult<String> {
        Ok(format!("/{bucket}/{object_key}"))
    }

    fn exists(&self, bucket: &str, object_key: &str) -> StorageResult<bool> {
        Ok(self.object_path(bucket, object_key).exists())
    }

    fn list(&self, bucket: &str, prefix: &str, recursive: bool) -> StorageResult<Vec<ObjectInfo>> {
        let bucket_dir = self.bucket_path(bucket);
        if !bucket_dir.is_dir() {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();
        let prefix_path = bucket_dir.join(prefix);

        if prefix_path.is_file() {
            // Exact object match
            if let Ok(meta) = fs::metadata(&prefix_path) {
                results.push(object_info_from_metadata(prefix, &prefix_path, &meta));
            }
            return Ok(results);
        }

        if !prefix_path.is_dir() && !prefix.is_empty() {
            return Ok(Vec::new());
        }

        let walk_dir = if prefix.is_empty() {
            bucket_dir.clone()
        } else {
            prefix_path.clone()
        };

        collect_objects(&walk_dir, bucket, prefix, recursive, &mut results)?;

        results.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(results)
    }
}

/// Recursively collect object info from a directory.
fn collect_objects(
    dir: &Path,
    bucket: &str,
    prefix: &str,
    recursive: bool,
    results: &mut Vec<ObjectInfo>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;

        if meta.is_dir() {
            if recursive {
                collect_objects(&path, bucket, prefix, recursive, results)?;
            }
            continue;
        }

        // Compute the object key relative to the bucket root.
        let key = path
            .strip_prefix(Path::new(bucket))
            .or_else(|_| path.strip_prefix(format!("{bucket}/")))
            .ok()
            .and_then(|p| p.to_str().map(|s| s.to_string()))
            .unwrap_or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string()
            });

        // Apply prefix filter
        if !key.starts_with(prefix) {
            continue;
        }

        results.push(object_info_from_metadata(&key, &path, &meta));
    }
    Ok(())
}

fn object_info_from_metadata(key: &str, path: &Path, meta: &fs::Metadata) -> ObjectInfo {
    let size = meta.len() as i64;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let content_type = content_type_for_extension(&format!(".{ext}"));
    let last_modified = meta.modified().unwrap_or(SystemTime::now());
    let etag = format!("{:x}", size);
    ObjectInfo {
        key: key.to_string(),
        size,
        content_type,
        last_modified,
        etag,
    }
}

// ---------------------------------------------------------------------------
// AssetStorage: Omega-specific path wrapper
// ---------------------------------------------------------------------------

/// Wraps a `Storage` with Omega-specific asset paths (`assets/<type>/<id>`).
pub struct AssetStorage<S: Storage> {
    storage: S,
    bucket: String,
}

impl<S: Storage> AssetStorage<S> {
    pub fn new(storage: S, bucket: &str) -> Self {
        AssetStorage {
            storage,
            bucket: bucket.to_string(),
        }
    }

    pub fn asset_path(&self, asset_type: &str, asset_id: &str) -> String {
        format!("assets/{asset_type}/{asset_id}")
    }

    pub fn upload_asset(
        &self,
        asset_type: &str,
        asset_id: &str,
        reader: &mut dyn Read,
        size: i64,
        content_type: &str,
    ) -> StorageResult<String> {
        let key = self.asset_path(asset_type, asset_id);
        self.storage
            .upload(&self.bucket, &key, reader, size, content_type)
    }

    pub fn download_asset(&self, asset_type: &str, asset_id: &str) -> StorageResult<Box<dyn Read>> {
        let key = self.asset_path(asset_type, asset_id);
        self.storage.download(&self.bucket, &key)
    }

    pub fn delete_asset(&self, asset_type: &str, asset_id: &str) -> StorageResult<()> {
        let key = self.asset_path(asset_type, asset_id);
        self.storage.delete(&self.bucket, &key)
    }

    pub fn asset_url(
        &self,
        asset_type: &str,
        asset_id: &str,
        expiry_secs: u64,
    ) -> StorageResult<String> {
        let key = self.asset_path(asset_type, asset_id);
        self.storage.get_url(&self.bucket, &key, expiry_secs)
    }

    pub fn asset_exists(&self, asset_type: &str, asset_id: &str) -> StorageResult<bool> {
        let key = self.asset_path(asset_type, asset_id);
        self.storage.exists(&self.bucket, &key)
    }
}

// ---------------------------------------------------------------------------
// content_type_for_extension
// ---------------------------------------------------------------------------

/// Return the MIME type for a file extension. Mirrors the Go
/// `ContentTypeForExtension` function.
pub fn content_type_for_extension(ext: &str) -> String {
    match ext.to_lowercase().as_str() {
        ".png" => "image/png".to_string(),
        ".jpg" | ".jpeg" => "image/jpeg".to_string(),
        ".webp" => "image/webp".to_string(),
        ".mp4" => "video/mp4".to_string(),
        ".webm" => "video/webm".to_string(),
        ".wav" => "audio/wav".to_string(),
        ".mp3" => "audio/mpeg".to_string(),
        ".ogg" => "audio/ogg".to_string(),
        ".glb" => "model/gltf-binary".to_string(),
        ".gltf" => "model/gltf+json".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn local_storage_roundtrip() {
        let root = std::env::temp_dir().join(format!("omega-storage-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let storage = LocalStorage::new(LocalConfig::new(&root));

        // Upload
        let data = b"hello world";
        let url = storage
            .upload(
                "mybucket",
                "myobject.txt",
                &mut Cursor::new(&data[..]),
                data.len() as i64,
                "text/plain",
            )
            .unwrap();
        assert_eq!(url, "/mybucket/myobject.txt");

        // Exists
        assert!(storage.exists("mybucket", "myobject.txt").unwrap());
        assert!(!storage.exists("mybucket", "nonexistent.txt").unwrap());

        // Download
        let mut buf = Vec::new();
        storage
            .download("mybucket", "myobject.txt")
            .unwrap()
            .read_to_end(&mut buf)
            .unwrap();
        assert_eq!(&buf, data);

        // Get URL
        let url = storage.get_url("mybucket", "myobject.txt", 3600).unwrap();
        assert_eq!(url, "/mybucket/myobject.txt");

        // List
        let objects = storage.list("mybucket", "", false).unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].key, "myobject.txt");
        assert_eq!(objects[0].size, 11);

        // Content type
        assert_eq!(content_type_for_extension(".png"), "image/png");
        assert_eq!(content_type_for_extension(".JPG"), "image/jpeg");
        assert_eq!(
            content_type_for_extension(".xyz"),
            "application/octet-stream"
        );

        // Delete
        storage.delete("mybucket", "myobject.txt").unwrap();
        assert!(!storage.exists("mybucket", "myobject.txt").unwrap());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn asset_storage_wrapper() {
        let root = std::env::temp_dir().join(format!("omega-storage-asset-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let storage = LocalStorage::new(LocalConfig::new(&root));
        let assets = AssetStorage::new(storage, "assets-bucket");

        assert_eq!(assets.asset_path("image", "abc123"), "assets/image/abc123");

        let data = b"image-data";
        assets
            .upload_asset(
                "image",
                "abc123",
                &mut Cursor::new(&data[..]),
                10,
                "image/png",
            )
            .unwrap();

        assert!(assets.asset_exists("image", "abc123").unwrap());

        let mut buf = Vec::new();
        assets
            .download_asset("image", "abc123")
            .unwrap()
            .read_to_end(&mut buf)
            .unwrap();
        assert_eq!(&buf, data);

        assets.delete_asset("image", "abc123").unwrap();
        assert!(!assets.asset_exists("image", "abc123").unwrap());

        let _ = fs::remove_dir_all(&root);
    }

    /// Go: `TestContentTypeForExtension` in `internal/storage/storage_test.go`
    /// — the Go table asserts the MIME type of each extension it names.
    #[test]
    fn content_type_for_extension_matches_the_go_table() {
        let cases = [
            (".png", "image/png"),
            (".jpg", "image/jpeg"),
            (".mp4", "video/mp4"),
            (".wav", "audio/wav"),
            (".glb", "model/gltf-binary"),
            (".xyz", "application/octet-stream"),
        ];
        for (ext, want) in cases {
            assert_eq!(
                content_type_for_extension(ext),
                want,
                "content type for {ext:?}"
            );
        }
    }
}
