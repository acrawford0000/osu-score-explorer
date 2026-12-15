# Score Explorer privacy policy

Score Explorer reads your selected osu! data on this computer. Browsing, calculating PP, comparing local scores, playing installed audio and exporting local replays all work offline. There is no Score Explorer account or project analytics service.

## What stays on this computer

The library stores imported scores, player names and IDs, file locations, beatmap information, calculated results and saved work. Preferences also use the local webview profile. Installed and portable copies can share this data under the same user account. Score Explorer does not encrypt the library.

Score Explorer validates your osu! API application details with osu! before saving them. Windows protects the saved details in the library with your account’s DPAPI keys. On macOS, details go into Keychain. On Linux, they go into your desktop’s Secret Service. On these two systems the library records only whether to reconnect automatically. If secure storage is unavailable for a new connection on macOS or Linux, the app keeps the details in memory for this session only. Access tokens stay in memory on all platforms.

**Disconnect** stops automatic reconnection and keeps saved details. Choose **Forget saved connection** in the API settings before removing the library. If deletion fails, unlock secure storage and try again. Removing the app or database can leave a separate Keychain or Secret Service entry behind. Revoke the application on osu! if needed.

The egui preview has its own API profile in `dev.score-explorer.egui/osu-api.sqlite`. Copying the score library excludes API details and the reconnect preference. **Use saved Tauri connection** copies the API details under your OS account and leaves the preview offline until you choose to connect. Forgetting the copy leaves the original connection intact.

To remove local data, close all copies and back up any data you want to keep before deleting the relevant application data folder. The egui preview uses `dev.score-explorer.egui` for settings and `dev.score-explorer.native` for its writable library. Tauri uses `dev.score-explorer.desktop`. These folders are under `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` on macOS and `$XDG_DATA_HOME` (usually `~/.local/share`) on Linux. Separately saved files such as exported replays, spreadsheets and downloaded beatmaps remain where you saved them. Only share databases and exports with permission.

## When the app goes online

Services can see ordinary connection information including your IP address, request time and the resource requested. Each service sets its own retention rules.

- Player names. Loading a library or selecting a player can request their public profile from osu.ppy.sh using their numeric account ID. This can happen automatically without API credentials. Names and earlier aliases are cached locally. Manual update mode only controls app updates.
- Updates. After your first-run choice, automatic and notification modes check GitHub Releases on startup and periodically while running. Automatic mode can fetch an installer on an unmetered connection. Choose Manual under Library & settings > App updates to check only on request. Update requests omit your scores, usernames, local paths and osu! credentials.
- Online replays and map lookup. Connecting your own osu! API application sends the client ID and secret to osu! for authorization. Requests to osu! can include score IDs, game mode or a beatmap file hash. You can leave these features disconnected.
- Beatmap downloads. Starting a download or enabling automatic map recovery sends beatmap set IDs to independent mirrors. Failed requests may be retried on another mirror. Providers in this build include mirror.nekoha.moe, api.nerinyan.moe, osu.direct, dl.sayobot.cn, beatconnect.io, osudl.org, catboy.best and mirror.hinamizawa.ai. The app does not send your osu! credentials to these mirrors. Leave recovery off if you wish to avoid these services.
- External programs. Opening a link or replay passes its URL or local file path to the chosen browser or client. Windows Setup may download Microsoft WebView2 if it is missing. Those products have their own privacy practices.

## Service policies

- [osu! privacy policy](https://osu.ppy.sh/legal/en/Privacy)
- [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
- [Microsoft Privacy Statement](https://privacy.microsoft.com/en-us/privacystatement)

Independent mirror operators may use other hosting providers and redirects. Check the operator's policy before enabling downloads. The project cannot control their logs.

Report privacy concerns through the [project repository](https://github.com/acrawford0000/osu-score-explorer). Keep credentials, local paths, real databases and other people's information out of public issues.
