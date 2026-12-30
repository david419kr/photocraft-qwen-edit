PhotoCraft Local Qwen AI build **261230**, based on upstream **0.25.0**. The date identifies this fork's build. The upstream number tracks the PhotoCraft release integrated into it.

## Updating an existing installation

Builds before 261207-0.24.2 reject extracted executables above 256 MiB. If the updater reports `Invalid executable entry in the update ZIP.`, download the Windows x64 ZIP below, close PhotoCraft, and manually replace `photocraft.exe` in your existing installation once. This build keeps the ZIP download limit at 256 MiB and supports extracted executables up to 512 MiB.

## Download and start

1. Download the Windows x64 ZIP below and extract it into a writable folder. Read the included `README.txt`.
2. Run `install-qwen-image21.cmd`, choose the model and optional translation setup, and wait for installation to complete.
3. Launch `photocraft.exe` and follow the guide to connect the local ComfyUI installation.

AI generation targets Windows x64 with an NVIDIA RTX GPU and a CUDA 13 compatible NVIDIA driver. Initial installation requires internet access and separate model downloads. Translation is optional. Existing ComfyUI, models and external upscalers are not upgraded by this release.

## Included

- PSD export preserves more editable effects. RAW Defaults adds resolution units, and compact PNG export remembers more settings.
- A new Fixed Size rectangle near the canvas edge moves inside at full size. Ellipses can extend beyond the edge. You can still drag an existing outline outside the canvas and back.
- Qwen generation, editing, Fill and removal, non-destructive layers, Undo/Redo, cancellation and document-local jobs.
- Model/text-encoder/CFG/Turbo controls, HyMT isolation and residency, XMP and Metadata None privacy including native saves, and AVIF support.
- Selected-tool/native-color persistence, Quick Mask Selected Areas, local selection erase, PR #27 external upscalers, portable updater and pinned installer dependencies.

The portable build was tested on Windows. Both CI platforms reported the same crop toolbar test setup mismatch. The focused job timed out, and the remaining cases passed separately. GPU memory use and model inference depend on your local setup. See [PR #38](https://github.com/david419kr/photocraft-qwen-edit/pull/38) for validation details.

## Guides

- [English guide](https://github.com/david419kr/photocraft-qwen-edit/blob/261230-0.25.0/README.md)
- [한국어 안내](https://github.com/david419kr/photocraft-qwen-edit/blob/261230-0.25.0/README.ko.md)

The ZIP contains the executable, portable marker, offline README, installer launcher, scripts and licenses. It excludes personal settings, images, models and external runtimes. The executable uses the static MSVC CRT. No separate CRT package is bundled. The original tested ZIP is published without rebuilding or repacking. A SHA256 sidecar and detailed release provenance are attached.
