# Score Explorer privacy policy

Score Explorer reads your selected osu! data on this computer. Browsing, calculating PP, comparing local scores, playing installed audio and exporting local replays all work offline. There is no Score Explorer account or project analytics service.

## What stays on this computer

The library stores imported scores, player names and IDs, file locations, beatmap information, calculated results and saved work. The Slint preview can read the Tauri library without changing it. On first launch on Windows it also reads supported settings, saved searches and retry lists from the local Tauri WebView profile. Slint saves preferences in its own `preferences.json`. A copied library is independent of Tauri. Score Explorer does not encrypt the library.

Score Explorer validates your osu! API application details with osu! before saving them. Windows protects the saved details in Slint’s separate `online.sqlite` with your account’s DPAPI keys. On macOS, details go into Keychain. On Linux, they go into your desktop’s Secret Service. On these two systems the API database records only whether to reconnect automatically. If secure storage is unavailable for a new connection on macOS or Linux, the app keeps the details in memory for this session only. Access tokens stay in memory on all platforms.

**Disconnect** stops automatic reconnection and keeps saved details. Choose **Forget saved connection** in the API settings before removing the library. If deletion fails, unlock secure storage and try again. Removing the app or database can leave a separate Keychain or Secret Service entry behind. Revoke the application on osu! if needed.

Copying a library excludes the API connection. Choosing **Use saved Tauri connection** explicitly copies it to the Slint profile and leaves Slint offline until you connect. Forgetting that copy leaves Tauri’s saved connection intact.

To remove Slint’s local data, choose **Forget saved connection**, close the preview and back up anything you want to keep. Remove only the `dev.score-explorer.slint` folder. It contains the preview’s own `library.sqlite` if created, `preferences.json` and `online.sqlite` if used. Leave Tauri’s separate `dev.score-explorer.desktop` folder intact. Both are under `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` on macOS and `$XDG_DATA_HOME` (usually `~/.local/share`) on Linux. Separately saved files such as exported replays, spreadsheets and downloaded beatmaps remain where you saved them. Only share databases and exports with permission.

## When the app goes online

Services can see ordinary connection information including your IP address, request time and the resource requested. Each service sets its own retention rules.

- Player names. Refreshing an account can request its public profile from osu.ppy.sh using its numeric account ID. Names and earlier aliases are cached locally.
- Updates. This preview uses manual downloads. Opening **Slint releases** takes you to GitHub in your browser.
- Online replays and map lookup. Connecting your own osu! API application sends the client ID and secret to osu! for authorization. Requests to osu! can include score IDs, game mode or a beatmap file hash. You can leave these features disconnected.
- Beatmap downloads. Starting a download or enabling automatic map recovery sends beatmap set IDs to independent mirrors. Failed requests may be retried on another mirror. Providers in this build include mirror.nekoha.moe, api.nerinyan.moe, osu.direct, dl.sayobot.cn, beatconnect.io, osudl.org, catboy.best and mirror.hinamizawa.ai. The app does not send your osu! credentials to these mirrors. Leave recovery off if you wish to avoid these services.
- External programs. Opening a link or replay passes its URL or local file path to the chosen browser or client. Those products have their own privacy practices.

## Service policies

- [osu! privacy policy](https://osu.ppy.sh/legal/en/Privacy)
- [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
- [Microsoft Privacy Statement](https://privacy.microsoft.com/en-us/privacystatement)

Independent mirror operators may use other hosting providers and redirects. Check the operator's policy before enabling downloads. The project cannot control their logs.

Report privacy concerns through the [project repository](https://github.com/acrawford0000/osu-score-explorer). Keep credentials, local paths, real databases and other people's information out of public issues.
