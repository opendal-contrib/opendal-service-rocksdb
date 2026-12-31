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
use opendal_core::raw::normalize_root;
use opendal_service_rocksdb::Rocksdb;

/// An exclusively created child directory that is removed on drop.
struct OwnedDatadir {
    path: PathBuf,
}

impl OwnedDatadir {
    fn new_in(parent: &Path, prefix: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);

        create_exclusive_child(parent, |attempt| {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            format!(
                "opendal-rocksdb-{prefix}-{}-{id}-{attempt}",
                std::process::id()
            )
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for OwnedDatadir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn create_exclusive_child(
    parent: &Path,
    mut name_for_attempt: impl FnMut(usize) -> String,
) -> OwnedDatadir {
    assert!(
        parent.is_dir(),
        "parent directory must already exist: {}",
        parent.display()
    );

    let mut attempt = 0;
    loop {
        let path = parent.join(name_for_attempt(attempt));
        match std::fs::create_dir(&path) {
            Ok(()) => return OwnedDatadir { path },
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                attempt += 1;
            }
            Err(err) => panic!(
                "failed to create exclusive temporary RocksDB directory {}: {err}",
                path.display()
            ),
        }
    }
}

/// An exclusively created child datadir under an existing parent directory.
/// The parent itself, existing databases, and existing keys are never touched.
struct ConfiguredDatadir {
    datadir: OwnedDatadir,
    root: Option<String>,
}

impl ConfiguredDatadir {
    fn new(prefix: &str) -> Self {
        let root = std::env::var("OPENDAL_ROCKSDB_ROOT")
            .ok()
            .filter(|value| !value.is_empty());
        let parent = std::env::var_os("OPENDAL_ROCKSDB_DATADIR")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty());
        Self::in_parent(parent.as_deref(), root, prefix)
    }

    fn in_parent(parent: Option<&Path>, root: Option<String>, prefix: &str) -> Self {
        let default_parent;
        let parent = match parent {
            Some(parent) => parent,
            None => {
                default_parent = std::env::temp_dir();
                &default_parent
            }
        };
        assert!(
            parent.is_dir(),
            "OPENDAL_ROCKSDB_DATADIR must name an existing parent directory: {}",
            parent.display()
        );
        Self {
            datadir: OwnedDatadir::new_in(parent, prefix),
            root,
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

    let op = build_operator(configured.datadir.path(), configured.root.as_deref())?;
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
        std::fs::read_dir(configured.datadir.path()).expect("read configured RocksDB datadir");
    assert!(
        entries.next().is_some(),
        "configured datadir should contain persisted RocksDB files"
    );

    let op = build_operator(configured.datadir.path(), configured.root.as_deref())?;
    assert_eq!(op.read("nested/object.bin").await?.to_vec(), payload);
    op.delete("nested/object.bin").await?;
    assert_eq!(
        op.stat("nested/object.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    drop(op);

    let op = build_operator(configured.datadir.path(), configured.root.as_deref())?;
    assert_eq!(
        op.stat("nested/object.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    Ok(())
}

#[tokio::test]
async fn root_scopes_keys_within_datadir() -> Result<()> {
    let dir = OwnedDatadir::new_in(&std::env::temp_dir(), "root-scope");
    let alpha = "/tenant-a/";
    let beta = "/tenant-b/";

    let op = build_operator(dir.path(), Some(alpha))?;
    op.write("shared/name.bin", b"alpha".to_vec()).await?;
    drop(op);

    let op = build_operator(dir.path(), Some(beta))?;
    assert_eq!(
        op.stat("shared/name.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    op.write("shared/name.bin", b"beta".to_vec()).await?;
    drop(op);

    let op = build_operator(dir.path(), Some(alpha))?;
    assert_eq!(op.read("shared/name.bin").await?.to_vec(), b"alpha");
    drop(op);

    let op = build_operator(dir.path(), Some(beta))?;
    assert_eq!(op.read("shared/name.bin").await?.to_vec(), b"beta");
    Ok(())
}

#[tokio::test]
async fn root_normalization_matches_published_normalizer() -> Result<()> {
    assert_eq!(normalize_root("a//./b"), "/a/b/");

    let parent = OwnedDatadir::new_in(&std::env::temp_dir(), "root-normalize-parent");
    let dir = OwnedDatadir::new_in(parent.path(), "root-normalize");
    let payload = b"normalized root bytes".to_vec();

    let op = build_operator(dir.path(), Some("a//./b"))?;
    op.write("nested/object.bin", payload.clone()).await?;
    drop(op);

    let op = build_operator(dir.path(), Some("/a/b/"))?;
    assert_eq!(op.read("nested/object.bin").await?.to_vec(), payload);
    drop(op);

    let op = build_operator(dir.path(), Some("/a/./c/"))?;
    assert_eq!(
        op.stat("nested/object.bin").await.unwrap_err().kind(),
        ErrorKind::NotFound
    );
    Ok(())
}

#[tokio::test]
async fn configured_datadir_preserves_existing_parent_database() -> Result<()> {
    let parent = OwnedDatadir::new_in(&std::env::temp_dir(), "existing-db-parent");
    let existing_db = parent.path().join("existing");
    std::fs::create_dir(&existing_db).expect("create existing fixture database directory");
    let sentinel = b"existing sentinel".to_vec();

    let op = build_operator(&existing_db, None)?;
    op.write("nested/object.bin", sentinel.clone()).await?;
    drop(op);

    let configured = ConfiguredDatadir::in_parent(Some(&existing_db), None, "configured");
    let datadir = configured.datadir.path().to_path_buf();
    assert!(datadir.starts_with(&existing_db));
    assert_ne!(datadir, existing_db);

    let op = build_operator(&datadir, None)?;
    op.write("nested/object.bin", b"fresh".to_vec()).await?;
    op.delete("nested/object.bin").await?;
    drop(op);
    drop(configured);
    assert!(!datadir.exists());
    assert!(existing_db.is_dir());
    assert!(parent.path().is_dir());

    let op = build_operator(&existing_db, None)?;
    assert_eq!(op.read("nested/object.bin").await?.to_vec(), sentinel);
    Ok(())
}

#[tokio::test]
async fn collision_preserves_existing_child_and_uses_fresh_directory() -> Result<()> {
    let parent = OwnedDatadir::new_in(&std::env::temp_dir(), "collision-parent");
    let occupied = parent.path().join("occupied");
    std::fs::create_dir(&occupied).expect("create occupied child");
    let sentinel = occupied.join("sentinel");
    std::fs::write(&sentinel, b"keep").expect("write collision sentinel");

    let fresh = create_exclusive_child(parent.path(), |attempt| {
        if attempt == 0 {
            "occupied".to_string()
        } else {
            "fresh".to_string()
        }
    });
    assert_eq!(fresh.path().file_name().expect("fresh file name"), "fresh");
    assert_eq!(std::fs::read(&sentinel).expect("read sentinel"), b"keep");

    let fresh_path = fresh.path().to_path_buf();
    drop(fresh);
    assert!(!fresh_path.exists());
    assert_eq!(
        std::fs::read(&sentinel).expect("read sentinel after cleanup"),
        b"keep"
    );
    Ok(())
}

#[tokio::test]
async fn existing_empty_parent_is_preserved() -> Result<()> {
    let parent = OwnedDatadir::new_in(&std::env::temp_dir(), "empty-parent");
    let parent_path = parent.path().to_path_buf();
    let configured = ConfiguredDatadir::in_parent(Some(parent.path()), None, "empty-parent-child");
    let datadir = configured.datadir.path().to_path_buf();
    assert_ne!(datadir, parent_path);

    let op = build_operator(&datadir, None)?;
    op.write("nested/object.bin", b"payload".to_vec()).await?;
    op.delete("nested/object.bin").await?;
    drop(op);
    drop(configured);

    assert!(!datadir.exists());
    assert!(parent_path.is_dir());
    let mut entries =
        std::fs::read_dir(&parent_path).expect("read preserved empty parent directory");
    assert!(entries.next().is_none());
    Ok(())
}
