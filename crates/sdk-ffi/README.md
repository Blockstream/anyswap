# anyswap-ffi

UniFFI bindings for the AnySwap client SDK, for Kotlin and Swift. An app
builds them from this crate, for Kotlin Multiplatform with
[Gobley](https://github.com/gobley/gobley), whose release pins the UniFFI
version the workspace uses.

## Build

```sh
cargo build -p anyswap-ffi --release
cargo run -p anyswap-ffi --features cli --bin uniffi-bindgen -- generate \
  --library target/release/libanyswap.dylib --language swift --out-dir target/bindings/swift
cargo run -p anyswap-ffi --features cli --bin uniffi-bindgen -- generate \
  --library target/release/libanyswap.dylib --language kotlin --out-dir target/bindings/kotlin
```

The library is `libanyswap.so` on Linux. Swift gets a source file, a header
and a module map for each of `anyswap`, `anyswap_core` and `anyswap_sdk`,
compiled together as one module. Kotlin gets a package for each:
`com.blockstream.anyswap`, `com.blockstream.anyswap.core` and
`com.blockstream.anyswap.sdk`, which the `uniffi.toml` of each crate names.

## Server versions

The driver works with a server of its own minor version or later, while the
bindings are at or above the server's minimum version. An app keeps creating
swaps after the server upgrades, until a release raises that minimum past its
bindings. An earlier server fails the quote, and a server whose minimum is
above the bindings fails the swap's creation, both with `UnsupportedVersion`.
See
[server versions](https://blockstream.github.io/anyswap/overview/#server-versions).

## Kotlin example

[`kotlin/examples/Swaps.kt`](https://github.com/Blockstream/anyswap/blob/main/crates/sdk-ffi/kotlin/examples/Swaps.kt) runs any number of
swaps in both directions and on both chains with one driver. Its Gradle project
builds the library and the bindings itself, and needs a JDK 21 or later:

```sh
cd kotlin
./gradlew run --args="bcrt1q... 50000 lnbcrt1... liquid:el1qq... liquid:30000"
```

It takes the server and Esplora URLs from `ANYSWAP_SERVER_URL`,
`ANYSWAP_BITCOIN_ESPLORA_URL` and `ANYSWAP_LIQUID_ESPLORA_URL`.
