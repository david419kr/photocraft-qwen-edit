# PhotoCraft Qwen Edit v0.25.0 candidate

The [published upstream release](https://github.com/storytold/photocraft/releases/tag/v0.25.0) has ID 501016290. The tag resolves directly to `ce1b4ec6683c161b9686fd20ccd735539a729eaa`. The fork base is `cde27334d75c2b8d0459b2a07f7bb97cd17094d2` from [PR #37](https://github.com/david419kr/photocraft-qwen-edit/pull/37). The common ancestor is `3d66f4ef4448acd3ff969884df052d4b8cacf2f7`. Keep the exact candidate SHA and the associated CI and Windows package evidence on the draft PR.

Fixed Size rectangular marquees follow upstream issue #18143 on placement. Moving an existing outline still preserves its off-canvas extent. Elliptical placement keeps the fork's full extent. The fork's portable updater controls installation. This update does not authorize a release or a merge to main.

Validation is pending. Cloud checks cannot establish device-specific CUDA memory use, interactive editing, or UI behavior on Windows.
