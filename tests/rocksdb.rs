// Copyright 2026 opendal-contrib authors
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use opendal_core::ErrorKind;
use opendal_core::Operator;
use opendal_core::Result;
use opendal_service_rocksdb::Rocksdb;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);

        let path = std::env::temp_dir().join(format!(
            "opendal-rocksdb-{prefix}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temporary RocksDB directory");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A disposable datadir and optional isolated root from the environment or a
/// temporary directory. The cleanup flag is only set when this test owns the
/// directory contents.
struct ConfiguredDatadir {
    datadir: PathBuf,
    root: Option<String>,
    cleanup: bool,
    _temp: Option<TempDir>,
}

impl ConfiguredDatadir {
    fn new(prefix: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );

        let configured_root = std::env::var("OPENDAL_ROCKSDB_ROOT")
            .ok()
            .filter(|value| !value.is_empty());
        let root = configured_root.map(|configured_root| {
            let base = configured_root.trim_end_matches('/');
            let namespace = format!("opendal-rocksdb-test-{id}/");
            if base.is_empty() {
                format!("/{namespace}")
            } else {
                format!("{base}/{namespace}")
            }
        });

        let configured_datadir = std::env::var("OPENDAL_ROCKSDB_DATADIR")
            .ok()
            .filter(|value| !value.is_empty());
        if let Some(datadir) = configured_datadir {
            let datadir = PathBuf::from(datadir);
            let existed = datadir.exists();
            let was_empty = existed
                && std::fs::read_dir(&datadir)
                    .map(|mut entries| entries.next().is_none())
                    .unwrap_or(false);
            if !existed {
                std::fs::create_dir_all(&datadir).expect("create configured RocksDB datadir");
            }
            Self {
                datadir,
                root,
                cleanup: !existed || was_empty,
                _temp: None,
            }
        } else {
            let temp = TempDir::new(prefix);
            Self {
                datadir: temp.path.clone(),
                root,
                cleanup: false,
                _temp: Some(temp),
            }
        }
    }
}

impl Drop for ConfiguredDatadir {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = std::fs::remove_dir_all(&self.datadir);
        }
    }
}

fn build_operator(datadir: &Path, root: Option<&str>) -> Result<Operator> {
    let mut builder =
        Rocksdb::default().datadir(datadir.to_str().expect("datadir path is valid UTF-8"));
    if let Some(root) = root {
        builder = builder.root(root);
    }
    Operator::new(builder)
}

#[tokio::test]
async fn datadir_roundtrip_reopens_persisted_bytes() -> Result<()> {
    let configured = ConfiguredDatadir::new("datadir");
    let payload = b"\x00rocksdb persisted bytes\xff".to_vec();

    let op = build_operator(&configured.datadir, configured.root.as_deref())?;
    op.write("nested/object.bin", payload.clone()).await?;
    assert_eq!(op.read("nested/object.bin").await?.to_vec(), payload);
    assert_eq!(
        op.stat("nested/object.bin").await?.content_length(),
        payload.len() as u64
    );
    let entries = op.list_with("/").recursive(true).await?;
    assert!(
        entries
            .iter()
            .any(|entry| entry.path() == "nested/object.bin"),
        "expected nested/object.bin in {entries:?}"
    );
    drop(op);

    let mut entries =
        std::fs::read_dir(&configured.datadir).expect("read configured RocksDB datadir");
    assert!(
        entries.next().is_some(),
        "configured datadir should contain persisted RocksDB files"
    );

    let op = build_operator(&configured.datadir, configured.root.as_deref())?;
    assert_eq!(op.read("nested/object.bin").await?.to_vec(), payload);
    op.delete("nested/object.bin").await?;
    assert_eq!(
        op.stat("nested/object.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    drop(op);

    let op = build_operator(&configured.datadir, configured.root.as_deref())?;
    assert_eq!(
        op.stat("nested/object.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    Ok(())
}

#[tokio::test]
async fn root_scopes_keys_within_datadir() -> Result<()> {
    let dir = TempDir::new("root-scope");
    let alpha = "/tenant-a/";
    let beta = "/tenant-b/";

    let op = build_operator(&dir.path, Some(alpha))?;
    op.write("shared/name.bin", b"alpha".to_vec()).await?;
    drop(op);

    let op = build_operator(&dir.path, Some(beta))?;
    assert_eq!(
        op.stat("shared/name.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    op.write("shared/name.bin", b"beta".to_vec()).await?;
    drop(op);

    let op = build_operator(&dir.path, Some(alpha))?;
    assert_eq!(op.read("shared/name.bin").await?.to_vec(), b"alpha");
    drop(op);

    let op = build_operator(&dir.path, Some(beta))?;
    assert_eq!(op.read("shared/name.bin").await?.to_vec(), b"beta");
    Ok(())
}
