# Translation coverage at the upstream release boundary

The v0.24.1 reference is PhotoCraft commit `0cae043362c0c54a9d99f7d8e89ed1a6b84da5d9` (release 470798631) with the shared and application catalogs from craft-i18n `e56d26244bbac099bfd42e23fb12f78a4be418a7`. The comparison fork is `85e813cc39c84402f1c0bb9811168f384bfe11ef`.

PhotoCraft originally used tests for complete translations while the catalogs lived in the app. Its move to central catalogs made missing wording informational: upstream commit `c3aa3f9e51` removed the exhaustive coverage tests and kept behavioral and catalog integrity checks. `cb297eeac1` moved source coverage to the xtask report. The fork retained its own catalog snapshots, including Korean and Qwen strings, and carried the older checks through integration (including `0276a31136`, `c7eefcb15a` and `10802f82f2`). The fork therefore still caught lost translations, but also rejected English fallback already present in the pinned release.

| Check | Original reason and scope |
| --- | --- |
| Menu, literal and preference labels | The Japanese localization foundation (`17d4cd0d78`) tested menus, source literals, and actual section, field and choice names from serialized preferences. |
| Generated filter/adjustment labels | Italian `dbf9d0d998`, Spanish `8d840eab59`, Russian `e4bc5c25e8`: command parameters, symbolic choices and gallery names fall outside the literal scanner. |
| Select dialogs | `56b192453e` covered the actual dialog registry, alternative title with ellipsis, and parsed parameter options. |
| History menu | `2b738e0c7c` covered registered History panel commands. |
| Camera metadata | `1ccdac4c94` checked the context-specific EXIF labels and the read-only dialog. Only missing catalog entries participate in parity. The German frame, values and read-only round trip still execute. |
| xtask source coverage | The fork retained the complete-catalog check in `c7eefcb15a`. It includes contexts and plurals as well as the UI and command sources. |
| Simplified Chinese brush sections | `b45dfde498` required painted Chinese labels and excluded English duplicates. The harness renders both the panel and the framework's options bar. This is a rendering check and has no baseline entries. |

Each JSON line in `upstream-gaps.jsonl` contains the check, the exact context, the exact source string, and sorted locale codes. Rows are sorted by the first three fields. An exception applies only to the same check and locale. A translated fork key stays protected even if the release lacks it. The xtask guard requires removing an exception when a catalog supplies the translation again.

The separate Japanese fallback warning currently covers the plain Qwen field label `Prompt`, introduced by fork commit `32173da2bf` and absent from the pinned upstream UI. Both fork completeness checks verify the actual English fallback before warning. The focused regression job surfaces the warning in Actions. Other locales, upstream keys, contextual labels, placeholders and catalog integrity remain subject to their existing checks. Review ownership again when changing the upstream pin.

## v0.24.1 comparison

Counts below are distinct missing (locale, context, source) tuples within each check. A key can participate in multiple checks. The fork-only difference was empty for each row.

| Check | Official release | Fork before this change |
| --- | ---: | ---: |
| Camera field contexts and title | 165 | 63 |
| Generated filter labels (Italian, Spanish, Russian) | 57 | 24 |
| History menu commands | 66 | 31 |
| Plain source literals | 26,181 | 22,502 |
| Registered menu strings | 1,315 | 187 |
| Preference section, field and choice labels | 1,271 | 866 |
| Select dialogs | 70 | 70 |
| xtask source keys with contexts and plurals | 12,394 | 10,308 |

The two rendered-UI probes used the fork assertions on otherwise pristine v0.24.1 application code. The brush probe found “Smoothing” in English in the options bar, alongside the translated Brush Settings row. Its shared test harness had only set PhotoCraft’s thread language; the framework read its own English frame host. The File Info probe found the translated German category and correct EXIF values, but saw “Make” because the test opened the dialog before the language preference had taken effect. Both harnesses now exercise the selected language through the normal frame lifecycle and keep the rendering assertions.

## Updating for a release

1. Record the release commit, its pinned craft-i18n commit, and the fork comparison commit. Use isolated worktrees and the pinned font and catalog inputs with embedding required.
2. Run each check's actual extraction on each source tree. For dynamic checks use that tree's command specs, parameter parser, preference serialization and choice functions, menu/History registries and camera fields. For the literal and xtask checks run their respective source scanners against each tree. Use identical locale selection and lookup semantics. Load the release's common and PhotoCraft catalogs and the fork's packed catalogs. Capture every missing tuple before applying any baseline.
3. Intersect the two sets by check, locale, context and source. Investigate every fork-only tuple and all behavioral failures. A known missing source literal cannot justify a generated-label or rendered-UI exception. Never generate a baseline from fork failures alone.
4. Sort and group the intersection as JSON lines. Review additions, prune restored translations and update the pins in this file. Run the UI, xtask, integrity, native and packaging gates against the final commit. The fork-only missing-key regression exercises the same difference function as the xtask gate.
