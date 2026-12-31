# Apache OpenDAL™ RocksDB Service

[![CI](https://github.com/opendal-contrib/opendal-service-rocksdb/actions/workflows/ci.yml/badge.svg)](https://github.com/opendal-contrib/opendal-service-rocksdb/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/LICENSE)

> **Note:** This project is maintained by the Apache OpenDAL™ PMC as a community-supported out-of-tree component under `opendal-contrib`. It is developed and released independently outside the Apache Software Foundation (ASF) release process. Apache OpenDAL, OpenDAL, and Apache are trademarks of the Apache Software Foundation.

`opendal-service-rocksdb` provides an embedded key-value storage backend backed by
RocksDB for applications built with Apache OpenDAL™.


## Use with `opendal-core`

Add the split crates directly:

```shell
cargo add opendal-core opendal-service-rocksdb
```

Pass a configured service builder to `Operator::new`:

```rust
use opendal_core::{Operator, OperatorRegistry, Result};
use opendal_service_rocksdb::{register_rocksdb_service, Rocksdb};

fn build_operator(builder: Rocksdb) -> Result<Operator> {
    Operator::new(builder)
}

fn register_for_uri() {
    register_rocksdb_service(OperatorRegistry::get());
}
```

`register_for_uri` is only needed for scheme-driven construction through
`Operator::from_uri` or `Operator::via_iter`.

Services that send HTTP requests also require an HTTP transport in
`OperationContext`. See the
[`opendal-core` composition example](https://crates.io/crates/opendal-core).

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

- [Service configuration and examples](https://opendal.apache.org/services/rocksdb)
- [Rust API documentation](https://docs.rs/opendal-service-rocksdb)
- [Apache OpenDAL documentation](https://opendal.apache.org/docs/)

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/LICENSE) and [NOTICE](https://github.com/opendal-contrib/opendal-service-rocksdb/blob/main/NOTICE).
