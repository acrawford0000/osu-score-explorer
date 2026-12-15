# Score Explorer user guide

[Back to osu! Score Explorer](../README.md)

## Install or update Score Explorer

Choose your system's download from the [latest stable release](https://github.com/acrawford0000/osu-score-explorer/releases/latest). The release includes SHA-256 checksums.

| System | Download | Start Score Explorer |
| --- | --- | --- |
| Windows x64 | `windows-x64-setup.exe` or `windows-x64-portable.zip` | Run Setup or extract the ZIP and open `Score Explorer.exe`. Portable copies need WebView2. |
| Ubuntu 24.04 x64 | `linux-x64-portable.tar.gz` | Extract the archive. From its folder, run `./score-explorer` in a terminal. |
| macOS 15 on Apple Silicon | `macos-arm64-portable.tar.gz` | Extract the archive. From its folder, run `./score-explorer` in Terminal. The executable is not notarized and macOS may block it. |

On Ubuntu, if a desktop library is missing, run `sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1 librsvg2-2 libxdo3 xdg-utils libdbus-1-3`.

Keep the entire portable folder together, including `Score Explorer.runtime` for lazer imports. In **Library & settings**, choose a folder containing `scores.db` for stable or `client.realm` for lazer. Save the folders and rescan. Your library and preferences stay in your user profile.

Portable editions default to manual update checks. You can turn on notifications. To update, download the new archive for your platform and extract it into a fresh folder.

### Installed Windows edition

If you have **0.10.0 or earlier**, run the [latest Windows setup](https://github.com/acrawford0000/osu-score-explorer/releases/latest) once. Setup reuses the existing Windows user installation. Your saved library and settings live in your Windows profile.

Open **Library & settings → App updates** to choose a mode. Automatic is selected on first launch. Acknowledge the update notice or choose a different mode to start.

- **Automatic** checks on launch and every 24 hours while open. It downloads updates on unmetered connections. You can cancel the download.
- **Notify only** checks on the same schedule and lets you start the download.
- **Manual** checks only when you press **Check for updates**.

The app reads a small file from the latest stable GitHub Release. GitHub sees normal connection details such as your IP address. Update requests contain no scores, player names, paths or osu! credentials. The app verifies the installer and signed version before offering installation and checks them again before running it.

Choose **Restart and update**, **Update when I close**, or **Later**. Check **Remember my choice** before choosing **Update when I close** to keep this behavior. Change **Always update when I close** in settings, or use **Skip this close** once. If the app is busy, finish or pause the work and try again. You can close without installing and come back to the verified update.

## Explore your scores

- Browse artwork cards or switch to a detailed score table.
- Copy selected scores across pages, a full page or a progression table for Discord. Export every matching row to CSV with player, source, mods and estimated FC gain.
- Search by song, artist, difficulty, or mapper. Both original and romanized spellings work. The default display uses the beatmap's romanized names where available. Turn off **Romanize Japanese song titles and artist names** in **Library & settings** to see the originals. Run **Rescan** once on an older library to import alternate names from available sources.
- Filter by player, mode, source, UTC dates, stars, PP, accuracy and misses. Match mods exactly, require several together or exclude them.
- Choose **Save search** to name a filter and sort combination. Reopening a search includes newly imported plays that match it.
- Reverse the sort order for oldest first or lower values first. **Best per map** keeps the highest result for the current sort metric per player, mode and revision across mods. Date keeps the latest play.
- Keep a player's stable and lazer scores together across matching usernames and known name changes, with one player option regardless of capitalization.
- Keep both clients selected or explore either history on its own.
- Connect multiple stable and lazer installations, including separate Songs folders.
- Explore an imported score history using beatmaps from your other connected libraries.
- Jump straight to the first or last page, or move ten pages at a time.
- Sort by PP, PP if FC, stars, accuracy, most recent, or potential FC PP gain.
- See achieved combo alongside the map's maximum combo.
- See hit counts on every card to understand exactly how a near-SS play fell short.
- Search and refine your library while results update in the background.

## Compare attempts and players

Open a score and expand **Attempt history** to compare it with your previous attempt, best PP, best accuracy or a play you choose. The default comparison matches player, map revision, mode, mods, rate and gameplay settings. You can widen it to include other settings. No replay is required.

**Compare players** pairs two imported histories on compatible plays. You can include maps that only one player has played. These views and the retry list use the full imported history independently of the filters in Explore.

## Keep your library current

The first import indexes installed beatmaps and saves successful calculations. Normal startup loads the saved library. **Rescan** checks source and map file information, shares a single index across folders, and updates affected plays. Use **Recheck all map files** if you replaced a file without changing its size or modification time.

Import progress shows the folder and current step. Pause, resume or cancel without losing completed folders. After an interruption, resume the remaining folders or discard the pending request. The interrupted folder may be read again. The background PP calculator prioritizes the open score and visible results. A paused or cancelled calculation stays stopped across launches until you resume or restart it.

Changed your osu! username? Open **Library & settings → Account links**. Paste a profile URL or enter an account ID, add previous names and review matching plays. Edit or remove a manual link and use **Undo link change** to reverse the last edit. Imported IDs and public profile history can continue to group scores after removal. Original names stay on the scores.

## Save your replays

Export available local **stable and lazer replays** as `.osr` files from score cards or score details. Choose a default export folder in Settings, or let the app ask on your first export and remember your choice. Exporting another copy keeps existing files safe.

After export, **Show in folder** reveals the saved replay. Turn on automatic reveal under **Library & settings → Replay actions**. **Open in osu!** uses the system’s `.osr` association by default. Choose stable and lazer launchers in that same section to change the default or use **Open with** for one replay. Opening from score details saves a replay first. A failed launch leaves the saved file available.

Playback depends on the selected client supporting the replay format and having the exact beatmap revision. A successful handoff means Explorer sent the file to the launcher. On macOS and Linux, choose a native lazer launcher or bundle, or a Wine launcher that accepts an absolute replay path for stable.

Missing a local replay? Connect **Online replays** in Settings to check osu! for available recordings, including when browsing a friend's imported score history. Cards show an **Online replay** button when one is available. Downloads use your replay export folder and can be exported again locally afterward. Some scores have no online recording or submitted score ID.

Online checks require your osu! API application's client ID and secret; your friend does not need to sign in. Connect once under **Library & settings → osu! API connection**, which includes setup instructions and a link to create an application. Sign in on osu!, open [OAuth applications](https://osu.ppy.sh/home/account/edit#new-oauth-application) and choose **New OAuth Application**. Enter **osu! Score Explorer** as the application name, leave **Application Callback URLs** blank and click **Register application**. Paste the **Client ID** into Score Explorer. Click **Show client secret** and copy the full value before leaving the page. Paste it into **Client Secret**, choose **Connect osu! API** and look for **Connected for this session**. Keep these values private. This shared connection supports replay checks and beatmap lookup.

Score Explorer uses Windows DPAPI, macOS Keychain or your Linux desktop’s Secret Service to remember the connection across launches. Unlock your keyring if prompted. If secure storage is unavailable on Linux or macOS, the connection lasts only for the current session.

## Hear an old favorite again

Open a score and choose **Play song** to listen to its installed beatmap audio from the beginning. Keep browsing with compact sidebar controls, expand them for seeking and volume, or drag a floating player wherever you want within the app.

## Recover missing beatmaps

Enable **automatic beatmap downloads** when importing a score history, or start them later in Settings. Choose a Songs folder and download missing sets **without video**, with progress and pause/resume controls. Matching scores, stars, PP, and FC estimates update as each set finishes.

**Resume saved batch** keeps the original player, destination and exact map revisions, even after a restart. Choose **Start new batch** to replace that selection. Older queues retain retryable jobs from the last destination and can include several players.

Download up to three sets at once. The app automatically tries other mirrors when a source is unavailable or rate limits requests.

Use your friend's `osu!.db` to identify maps, or configure osu! API lookup when you only have `scores.db`. Recovery follows your selected player. Older or edited map versions may be unavailable from mirrors; PP is calculated only when the exact version is found.

Open an expanded score to visit its page on the osu! website when an online score ID is available.

## Find your next goal

- **One miss chokes:** the plays that came close.
- **SS chokes:** find near-perfect plays and choose your own **Max non-300s** limit. One miss, two 50s, or three 100s can all be worth revisiting.
- **Combo chokes:** zero-miss plays that still fell short of a full combo.
- **Full combos and SS scores:** revisit your achievements.
- **PP if FC:** compare your result with an estimated full-combo result.

Set minimum and maximum star ratings to explore a difficulty range. Your filters work together, so you can search for something as specific as recent HD one-miss plays above 6 stars, or older SS opportunities with at most three non-300 judgments.

Setting **Maximum misses** shows 1–N misses and excludes zero-miss plays. **Max non-300s** shows 1–N imperfect judgments and excludes SSs, while keeping FCs with 100s or 50s. Clear either field to remove that limit.

## Pick a retry for tonight

Open **Retry list**, choose a player and mode, and look under **Suggested retries**. Explorer considers older near misses, including favorites from years ago. Only recent results set the automatic difficulty limit.

- Strong plays are full combos or close runs at 94% accuracy or better. Explorer groups comparable speeds and difficulty modifiers and requires six different map revisions in the last 120 days. Each map counts once, even after repeated attempts.
- The ceiling is the 70th percentile of the per-map median star ratings plus 0.15★. If the last 30 days also have six qualifying maps and suggest a lower limit, that lower limit wins.
- With a 4.65★ ceiling, an old 4.6★ choke can qualify while a 6.8★ choke stays out. Two recent runs below 90% accuracy or above six misses after the last close attempt pause a suggestion. A new close attempt can bring it back.
- Up to five goals are ranked by repeated close attempts, misses, accuracy, combo, recency and fit. Estimated PP gain has a small influence. A full combo already on record removes that target from suggestions. **Count FCs with any mods** widens the completion check.
- **Maximum stars** lowers the ceiling or sets a cap for groups with sparse history. You can always choose **Add to retry list** on a score, add notes, reorder targets, mark them done, or undo a removal. Pins stay visible when a later FC is found.

This is a difficulty estimate based on retained scores. The app uses the latest scan for map availability. Different patterns can feel very different at the same star rating.

Each retry suggestion shows the original PP and an estimated full-combo PP when available. The difference applies to that play. Profile PP also depends on how your other plays are weighted.

Launch with `--retry-list` to open osu!standard retries for the default player and check for new scores in connected folders. This shortcut leaves pending imports available to resume and skips automatic beatmap downloads.

## See your progression

Explore average **star rating, PP, and accuracy** by month or year. Hover or focus a chart point to see its average and sample size. Select it or a table period to open the contributing scores. **Back to progression** returns to the chart. All dates use UTC.

Choose a player and mode. Remove individual filters or turn on **Full history** to temporarily ignore Explorer filters. Compare all attempts with the best result per map and mod combination in each period.

## Make it yours

Keep the original Explorer theme, switch to light mode, or try **Bento, Serika Dark, Nord, Catppuccin, Paper, osu! Web Dark, and Discord Dark**. Your theme, score filters, sort order, and card/table preference are remembered between sessions.

Choose **Lazer 2026 rules** or the previous **rosu-pp** calculator in Settings. Separate saved results let you switch between them without losing earlier calculations. Stars, PP, and PP if FC calculate in the background.

## Credits

Built with [Tauri](https://tauri.app/) and [Svelte](https://svelte.dev/). Score reading uses [osu-db](https://github.com/kovaxis/osu-db). Calculators use [rosu-pp](https://github.com/MaxOhn/rosu-pp) and the [2026 rules port](https://github.com/Raregendary/rosu-pp-gemini). Concurrent downloads use [osu-downloader](https://github.com/DesireThings/osu-shelf-legacy/tree/main/osu-downloader). Additional color palettes draw from [Monkeytype's themes](https://github.com/monkeytypegame/monkeytype/blob/master/frontend/src/ts/constants/themes.ts).

An independent community project, unaffiliated with the osu! team.

Licensed under [GPL-3.0](../LICENSE). See [third party acknowledgements](../THIRD_PARTY_NOTICES.md).
