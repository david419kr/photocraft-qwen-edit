# PhotoCraft v0.24.2 integration

The upstream Releases API identifies stable release 471565087, published on 2026-12-06 at 22:08:54 UTC. Tag v0.24.2 resolves to bdc42775ff6d07b65929c3e9bd56efa6c64fc5dc. The candidate starts at fork main f6bd41f77befbd03fc25a428809eba5ce7ea848a, the merge of PR #31.

The merged UI dispatch preserves AI reference synchronization alongside the new Smart Object hint. Selection Brush and AI fields share the automation parameter list. Document captions retain bidirectional layout and the upstream copyright indicator. PNG export combines the fork’s metadata removal policy with Quick Export resolution support. The local codec uses the workspace craft-libs revision and retains AVIF features.

The candidate workflow checks both parents and builds the Windows x64 MSVC portable package with static CRT. The draft PR and its matching Actions artifacts are the record for exact-head test results, executable provenance and the ZIP digest when available. Actual CUDA inference, residency and interactive Windows UI require separate verification.
