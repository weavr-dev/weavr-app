# The core's contract

A copy of two crates of [`weavr`](https://github.com/weavr-dev/weavr) at commit
`0c390ff808f80bfeaca9592abac2e259c61ace66`: `weavr-types` and `weavr-client`, which describe the local channel between the core and its surfaces.

**Do not change them here.** What the app needs from them is asked for in the `weavr` repository. This folder becomes a Git dependency once that repository is public.

`python core/renew.py <clone of weavr>` renews the copy from the clone's `origin/main`; with `--check` it says whether somebody changed it. `Cargo.toml` is that of the `weavr` workspace, cut down to what the two crates inherit.
