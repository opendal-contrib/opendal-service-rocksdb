# opendal-service-rocksdb

[![CI](https://github.com/opendal-contrib/opendal-service-rocksdb/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-rocksdb/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/opendal-service-rocksdb.svg)](https://crates.io/crates/opendal-service-rocksdb)
[![docs.rs](https://img.shields.io/docsrs/opendal-service-rocksdb)](https://docs.rs/opendal-service-rocksdb)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/LICENSE)

`opendal-service-rocksdb` provides an embedded key-value storage backend backed by
RocksDB for applications built with `opendal-core`.

This project is an independent, community-maintained service derived from the
RocksDB service in Apache OpenDAL. It is developed and released outside the
Apache Software Foundation (ASF), and it is not an Apache OpenDAL or ASF release.
The Apache OpenDAL PMC does not maintain, audit, endorse, provide user support, or handle security/CVE reports for this project.
Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

## Compatibility

| `opendal-service-rocksdb` | `opendal-core` |
| --- | --- |
| 0.60.0 | 0.60.0 |

## Use with `opendal-core`

Add the split crates directly:

```shell
cargo add opendal-core@0.60.0 opendal-service-rocksdb@0.60.0
```

Pass a configured service builder to `Operator::new`, or register the service
with the global `OperatorRegistry` to construct operators from URIs:

```rust
use opendal_core::{Operator, OperatorRegistry, Result};
use opendal_service_rocksdb::{Rocksdb, register_rocksdb_service};

fn build_operator(builder: Rocksdb) -> Result<Operator> {
    Operator::new(builder)
}

fn register_for_uri() {
    register_rocksdb_service(OperatorRegistry::get());
}

fn open_from_uri() -> Result<Operator> {
    register_for_uri();
    Operator::from_uri("rocksdb:///var/lib/example?root=prefix")
}
```

Direct construction with `Operator::new` does not require registration.
URI-based construction through `Operator::from_uri` or `Operator::via_iter` uses
the global registry, so register the `rocksdb` scheme with
`register_rocksdb_service(OperatorRegistry::get())` first.

## Testing

The integration tests exercise the real RocksDB backend through `Operator`
using exclusively created child datadirs under existing parent directories.
Collectively, the suite covers `datadir` and `root` configuration (including
root normalization), database reopening for persisted bytes, and protection of
existing parent directories and keys.

RocksDB builds from source by default. To link a prebuilt library, set
`ROCKSDB_LIB_DIR` to the directory containing `librocksdb.so` and add that
directory to `LD_LIBRARY_PATH` when running tests. CI installs the RocksDB build
dependencies and reuses the RocksDB 10.4.2 cache at `/tmp/rocksdb`.

Run the same test entry point locally and in CI:

```shell
cargo test
```

The tests do not load `.env` automatically. The optional
`OPENDAL_ROCKSDB_DATADIR` variable from `.env.example` names an existing parent
directory in which the configuration test exclusively creates a fresh child
database; `OPENDAL_ROCKSDB_ROOT` sets its root prefix. The parent directory,
existing databases, and existing keys are never modified or removed, and only
the created child is cleaned up. The test harness treats
`OPENDAL_ROCKSDB_DATADIR` as this parent directory, while the builder `datadir`
option still names the database directory itself. For example:

```shell
parent="$(mktemp -d)"
OPENDAL_ROCKSDB_DATADIR="$parent" OPENDAL_ROCKSDB_ROOT=/ \
  cargo test --test rocksdb datadir_roundtrip
rmdir "$parent"
```

## Documentation

- [Rust API documentation](https://docs.rs/opendal-service-rocksdb/0.60.0)
- [RocksDB service configuration and examples](https://docs.rs/opendal-service-rocksdb/0.60.0/opendal_service_rocksdb/struct.Rocksdb.html)
- [`opendal-core` documentation](https://docs.rs/opendal-core/0.60.0/opendal_core/)

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/LICENSE) and [NOTICE](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/NOTICE).
