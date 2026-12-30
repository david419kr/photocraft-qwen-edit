#!/usr/bin/env python3
"""Run the handoff's focused gates; preserve logs and reject empty test filters."""
import json
import re
import subprocess
from pathlib import Path


def main():
    root = Path(__file__).resolve().parents[1]
    output = root / "target" / "qwen-regressions"
    output.mkdir(parents=True, exist_ok=True)
    cases = [
        ("engine-quick-mask", ["-p", "photocraft-engine-core", "--lib", "quick_mask"]),
        ("engine-quick-mask-paint", ["-p", "photocraft-engine", "--test", "it", "quick_mask"]),
        ("ui-quick-mask", ["-p", "photocraft-ui-egui", "--lib", "quick_mask"]),
        ("engine-local-erase", ["-p", "photocraft-engine-core", "--lib", "erase_external"]),
        ("io-memory-policy", ["-p", "photocraft-io", "--lib", "memory::tests"]),
        ("compose-cmyk", ["-p", "photocraft-compose", "--lib", "cmyk::tests"]),
        ("io-psd-budget", ["-p", "photocraft-io", "--lib", "psd_budget::tests"]),
        ("app-gpu-startup", ["-p", "photocraft", "--bin", "photocraft", "gpu_startup::tests"]),
        ("ui-tool-colors", ["-p", "photocraft-ui-egui", "--lib", "tool_colors_"]),
        ("engine-fixed-size-marquee", ["-p", "photocraft-engine-core", "--lib", "unclipped_marquee"]),
        ("engine-empty-clipped-selection", ["-p", "photocraft-engine-core", "--lib", "subtract_clears_selection"]),
        ("ui-fixed-size-marquee", ["-p", "photocraft-ui-egui", "--lib", "fixed_size_keeps_the_off_canvas_part_when_its_outline_moves"]),
        ("engine-tool-presets", ["-p", "photocraft-engine-core", "--lib", "tool_presets_"]),
        ("ui-selected-tool", ["-p", "photocraft-ui-egui", "--lib", "selected_tool_"]),
        ("app-update-notice", ["-p", "photocraft", "--bin", "photocraft", "updates::tests"]),
        ("ui-update-notice", ["-p", "photocraft-ui-egui", "--lib", "updates_ui::tests"]),
        ("app-launch-args", ["-p", "photocraft", "--bin", "photocraft", "launch_args::tests"]),
        ("app-updater", ["-p", "photocraft", "--bin", "photocraft", "updater::tests"]),
        ("app-directories", ["-p", "photocraft", "--bin", "photocraft", "app_dirs::tests"]),
        ("app-format-filters", ["-p", "photocraft-ui-egui", "--lib", "file_dialog::tests::every_open_format_has_its_own_filter"]),
        ("ui-updates", ["-p", "photocraft-ui-egui", "--lib", "updates::tests"]),
        ("engine-external-upscalers", ["-p", "photocraft-engine-core", "--lib", "upscale::"]),
        ("engine-ai", ["-p", "photocraft-engine-core", "--lib", "ai_"]),
        ("engine-comfyui", ["-p", "photocraft-engine-core", "--lib", "comfyui"]),
        ("engine-web-metadata", ["-p", "photocraft-engine-core", "--lib", "web_cmds::tests"]),
        ("engine-prefs", ["-p", "photocraft-engine-core", "--lib", "prefs"]),
        ("ui-ai", ["-p", "photocraft-ui-egui", "--lib", "ai_"]),
        ("ui-field-wheel", ["-p", "photocraft-ui-egui", "--lib", "field_wheel_app_tests"]),
        ("ui-widgets", ["-p", "photocraft-ui-egui", "--lib", "widgets"]),
        ("ui-export", ["-p", "photocraft-ui-egui", "--lib", "export_dialog::tests"]),
        ("ui-history", ["-p", "photocraft-ui-egui", "--lib", "history"]),
        ("ui-base-catalogs", ["-p", "photocraft-ui-base", "--lib", "i18n::"]),
        ("ui-fixed-size-edges", ["-p", "photocraft-ui-egui", "--lib", "marquee_fixed_size_edge_tests"]),
        ("ui-catalogs", ["-p", "photocraft-ui-egui", "--lib", "i18n::"]),
        ("ui-preference-labels", ["-p", "photocraft-ui-egui", "--lib", "preference_labels_are_translated"]),
        ("ui-documented-tools", ["-p", "photocraft-ui-egui", "--lib", "documented_tool_list_matches_tool_all"]),
        ("avif", ["-p", "craft-image-codecs", "--features", "avif,avif-decode", "--test", "it", "avif::"]),
        ("png-metadata", ["-p", "craft-image-codecs", "--test", "it", "png_clean_metadata::"]),
        ("io-metadata", ["-p", "photocraft-io", "--test", "it", "metadata_clean::"]),
        ("io-streamed-metadata", ["-p", "photocraft-io", "--lib", "streamed_png_metadata_none"]),
        ("io-xmp", ["-p", "photocraft-io", "--test", "it", "xmp_export::"]),
        ("io-flat", ["-p", "photocraft-io", "--test", "it", "flat::"]),
        ("panic-hunt", ["-p", "photocraft-engine", "--test", "panic_hunt", "--", "--ignored"]),
    ]
    source_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    results = []
    for name, args in cases:
        command = ["cargo", "test", "--locked", *args]
        print("Running", name, flush=True)
        with (output / (name + ".log")).open("w", encoding="utf-8") as log:
            completed = subprocess.run(command, cwd=root, stdout=log, stderr=subprocess.STDOUT)
        text = (output / (name + ".log")).read_text(encoding="utf-8", errors="replace")
        for line in text.splitlines():
            if line.startswith("warning: translation coverage: "):
                print("::warning::" + line.removeprefix("warning: ").replace("%", "%25"), flush=True)
        counts = re.findall(r"test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
        passed = sum(int(p) for p, _, _ in counts)
        failed = sum(int(f) for _, f, _ in counts)
        ignored = sum(int(i) for _, _, i in counts)
        ok = completed.returncode == 0 and passed > 0 and failed == 0
        results.append(dict(name=name, command=command, exit_code=completed.returncode,
                            passed=passed, failed=failed, ignored=ignored, source_sha=source_sha, ok=ok))
        (output / "results.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
        print(f"{name}: {passed} passed, {failed} failed, {ignored} ignored, exit {completed.returncode}", flush=True)
        if not ok:
            print(text[-12000:])
    unsuccessful = [result["name"] for result in results if not result["ok"]]
    if unsuccessful:
        raise SystemExit("Failed or selected no executed tests: " + ", ".join(unsuccessful))


if __name__ == "__main__":
    main()
