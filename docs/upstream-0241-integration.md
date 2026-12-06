# PhotoCraft v0.24.1 integration

Upstream release 470798631 was published on 2026-12-06 at 01:24:08 UTC. Tag v0.24.1 resolves directly to 0cae043362c0c54a9d99f7d8e89ed1a6b84da5d9 and includes the Windows monitor-profile revert from upstream PR 20947. Fork main was 174545cc4ebb4d6bd39ed8f0900c35248f683571. This integration supersedes the unpublished v0.24.0 checkpoint a4dc661b7ecdb82793ed62e0a0a51a16692d6ea7. The draft PR and its head-specific Actions runs track validation and portable package provenance.

The fork's corpus runner addresses the codec by its dependency alias in IO and both engine packages. AVIF encode and decode are enabled for the image corpus. The standalone RAW package writes its diagnostic RGB PNG through the workspace's image dependency, without introducing a dependency on another standalone crate. This removes only the RAW example's codec edge from the lockfile. The browser build still selects the codec package directly.

The candidate workflow selects the Rust 1.95 toolchain for regressions and explicitly selects current stable for early Clippy. Without the environment override, the repository toolchain file took precedence over the runner's selected default. Windows packaging already invoked Cargo 1.95 explicitly. The paint-dependent Quick Mask cases run with the complete engine registry alongside the core-only mask cases.

Translation coverage is a known open gate. The base catalogs covered every plain literal scanned by the fork's test. On draft head d305e43f2d0f02fd29d612feb06d8b0713af1ba7 the same scanner found 743 distinct English UI strings missing from at least one complete locale, including 703 in Korean and 700 in Japanese. The source pin is e56d26244bbac099bfd42e23fb12f78a4be418a7. The catalog coverage assertions remain enabled.
