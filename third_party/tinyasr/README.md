# tinyasr (vendored source)

Vendored pure-Rust source of [`tinyasr`](https://github.com/dkaraush/tinyasr) (Apache-2.0) pinned to upstream commit `c2e03f2`.

## Why vendored?
The upstream Git repository commits ~1.3 GB of pre-trained `.tzf` model weights under `models/`, making a Cargo `git` dependency fetch ~1.9 GB (~3.2 GB checked out). VoxDock downloads TinyASR weights on demand from Hugging Face at runtime, so only the ~800 KB Rust library source (`Cargo.toml`, `LICENSE`, `src/`, `include/`) is kept here.

## Local adjustments
- Removed `[profile.release]` from `Cargo.toml` to avoid Cargo's ignored-profile warning on non-root path dependencies.
- Removed `models/`, `web/`, and `benchmark.*`.
