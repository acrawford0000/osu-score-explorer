# Score Explorer desktop comparison

**15 December 2026 · Windows x64 · 61,206 distinct plays**

Nuklear had the smallest memory footprint in both views. Slint used about 5 MiB more in cards and 3 MiB more in the table. For this library, switching from cards to the table saved the most memory in Tauri, about 69 MiB.

## Memory while browsing

All figures are **MiB of private working set** across the app and its child processes. Each cell shows the median of three launches. Parentheses give the range across launches. The peak columns use the highest sample in each launch, including loading.

| Windows edition | Cards | Cards peak | Table | Table peak | Portable ZIP |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Tauri 0.12.1](https://github.com/acrawford0000/osu-score-explorer/releases/tag/v0.12.1) | 429.6 (424.5–433.3) | 506.1 | 360.6 (358.7–363.2) | 505.1 | 49.2 MiB |
| [egui 0.1.0](https://github.com/acrawford0000/osu-score-explorer/releases/tag/egui-v0.1.0) | 100.0 (95.9–100.5) | 132.9 | 92.9 (92.8–93.1) | 132.9 | 51.0 MiB |
| [Slint 0.1.0](https://github.com/acrawford0000/osu-score-explorer/releases/tag/slint-v0.1.0) | 62.5 (62.2–63.0) | 99.9 | 56.6 (56.3–56.8) | 99.9 | 52.4 MiB |
| [Nuklear 0.1.0](https://github.com/acrawford0000/osu-score-explorer/releases/tag/nuklear-v0.1.0) | 57.4 (57.2–59.3) | 99.0 | 53.2 (53.2–53.4) | 99.6 | 47.6 MiB |

Tauri remains the default edition with an installer and in-app updates on Windows. The three previews use separate manual downloads. Keep the bundled reader next to the executable for lazer imports. Download sizes include that reader.

## What changes between editions?

The [Tauri interface](../src) uses Svelte and the system WebView. [egui](https://github.com/acrawford0000/osu-score-explorer/blob/egui-v0.1.0/egui/Cargo.toml) uses eframe with its OpenGL renderer. The [Nuklear port](https://github.com/acrawford0000/osu-score-explorer/blob/nuklear-v0.1.0/nuklear/build.rs) uses custom C code for Windows GDI and a second implementation using SDL, Cairo and Pango on Linux and macOS. That gives direct control over drawing and comes with two platform implementations to maintain.

The [Slint port](https://github.com/acrawford0000/osu-score-explorer/blob/slint-v0.1.0/slint/ui/main.slint) uses one software-rendered UI on all three platforms. Slint handles text input, focus and drawing, while Rust still computes much of the layout. It reused much of the work on Nuklear’s score browser, so the time spent on the two ports is hard to compare directly.

## CPU during the same runs

These are accumulated CPU seconds across all threads in the first ten seconds after launch. Multiple threads can consume CPU at the same time. Native windows can appear before their scores load, so these measurements cannot tell you which app becomes usable first.

| Edition | Cards | Table |
| --- | ---: | ---: |
| Tauri | 7.95 s | 6.84 s |
| egui | 2.09 s | 2.14 s |
| Slint | 1.14 s | 0.95 s |
| Nuklear | 1.78 s | 1.47 s |

During the last four seconds the median Tauri run used about 47 ms of CPU in each view. The native previews were below the timer’s resolution. This test covered an idle results page. It did not measure scrolling, audio playback, sustained imports, GPU memory, or battery life.

## How to interpret the numbers

- **Machine.** Windows 10 x64 build 19045, Ryzen 7 5800XT, 16 logical processors, GeForce RTX 3070. Windows results may differ on other machines and cannot predict macOS or Linux memory usage.
- **Library.** One SQLite backup passed its integrity check. It held 52,113 stable rows and 20,384 lazer rows. Resolving 11,291 linked duplicates left 61,206 plays. The benchmark copy selected the rosu calculator and cleared the default player to keep the query consistent. All four apps used the same snapshot, both sources, all players, osu!standard, highest PP first, and a 1320 × 830 client area. That selection matched 52,055 plays. Each app used its own normal page size and cover loading strategy.
- **Builds.** The three native executables matched the hashes of their Windows ZIP contents. Tauri used an optimized build from [the 0.12.1 source](https://github.com/acrawford0000/osu-score-explorer/commit/81eb2599b5ff998c4ea32b5bca91ee423267f014) with an isolated profile, manual updates, a view selector and a one-time check of the rendered result count. Tauri rendered 36 scores on page one. A fresh WebView profile can behave differently from a returning user’s cached profile. The egui and Nuklear measurements use the published 0.1.0 builds, which predate the later branch updates to credential storage.
- **Sampling.** Each of the 24 launches ran separately on a private desktop for 14 seconds. Windows job objects tracked each process tree, including the Tauri host and six [WebView2 processes](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-model) on runtime 158.0.4370.61. The native previews each used one process. The median interval was 21 ms, so a short spike could fall between samples. Settled memory is the median during seconds 10–14. [Private working set](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2) counts resident memory private to each process, avoiding duplicate counts of shared pages.
- **Scope.** This compares complete applications, including how each keeps scores and artwork in memory. Framework choice alone cannot explain all the differences. Online features and update downloads were outside the workload. The snapshot hash and installed database file metadata stayed unchanged.

## Do Tauri and Slint select the same plays?

For the selected player, the Tauri and Slint filters returned identical sets of score IDs in all 24 cases. These covered all scores, one-miss chokes, SS chokes, combo chokes, full combos and SS scores across the four game modes.

The [Tauri retry logic](../src/lib/retry.ts) and [Slint retry logic](https://github.com/acrawford0000/osu-score-explorer/blob/a09cbd9764e35be9e9bd82824cf623b0cc4206fc/slint/src/retry/algorithm.rs) also produced the same ordered score IDs. All 64 skill groups matched by label and distinct map count. Comfort ratings and difficulty ceilings matched within 0.00000001 stars wherever there was enough data to calculate them. Both used the same evaluation time and the player's saved dismissals, with each app reading its own format. There were five suggestions each for standard and taiko, and none for catch or mania. This checks one player's history at one point in time.

## Separate checks with real game folders

The shared Rust backend scanned three stable folders and one lazer folder using a disposable copy of the benchmark database. The first scan detected 38 new scores, calculated 38 and finished with 61,242 distinct plays after reconciliation in 239.4 seconds. An immediate repeat took 9.7 seconds, reported unchanged sources and performed zero new calculations. These were individual runs against an existing index. The timings include filesystem and cache effects and are separate from the browsing test.

The backend found installed audio for both clients. It verified local files in three ordered samples of 100 plays each and exported one replay from each group into a temporary directory. The samples covered stable, lazer legacy and lazer native plays. This checked lookup and export without playing music or launching osu!.

The packaged Slint preview also ran offscreen against the existing library. The selected player's 21,592 standard plays included 241 SS chokes. Checks covered score details, retries, comparison, progression, Unicode search, independent minimum and maximum star filters, saved searches, and resizing. Separate disposable profiles exercised first launch without Tauri, copying an existing library, source setup, account linking and undo, all nine themes, and reopening with saved preferences. A disconnected audio queue exercised pause, seeking, volume and moving the floating player without opening an audio device. Personal databases, screenshots, local paths and replay files are excluded from this report.
