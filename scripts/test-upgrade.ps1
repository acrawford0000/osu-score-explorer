[CmdletBinding()]
param(
    [ValidateSet('Direct', 'OnClose', 'Restart', 'Reject', 'Live')]
    [string] $Mode = 'OnClose'
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or -not $IsWindows -or -not $env:RUNNER_TEMP) {
    throw 'Run the upgrade test only on a disposable GitHub-hosted Windows runner.'
}

$assets = Join-Path $env:RUNNER_TEMP 'upgrade'
$installPath = Join-Path $env:RUNNER_TEMP 'Score Explorer upgrade test'
$binary = Join-Path $installPath 'score-explorer.exe'
$dataPath = Join-Path $env:LOCALAPPDATA 'dev.score-explorer.desktop'
$database = Join-Path $dataPath 'library.sqlite'
$gameSource = Join-Path $env:RUNNER_TEMP 'Upgrade test game source'
$debugPort = 9222
$driver = Join-Path $PSScriptRoot 'test-upgrade.cjs'
$testDependencies = Join-Path $env:RUNNER_TEMP 'score-explorer-test-dependencies'
$previous = Join-Path $assets 'osu-score-explorer-0.12.0-windows-x64-setup.exe'
$final = Join-Path $assets 'osu-score-explorer-0.12.1-windows-x64-setup.exe'
$manifest = Join-Path $assets 'latest.json'
$knownInstallPaths = @(
    (Join-Path $env:LOCALAPPDATA 'Score Explorer')
    (Join-Path $env:LOCALAPPDATA 'Programs\Score Explorer')
    (Join-Path $env:ProgramFiles 'Score Explorer')
    (Join-Path 'C:\Program Files (x86)' 'Score Explorer')
)

function Get-InstallEntries {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
        'HKCU:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    foreach ($root in $roots) {
        if (Test-Path -LiteralPath $root) {
            Get-ChildItem -LiteralPath $root | Get-ItemProperty |
                Where-Object { $_.DisplayName -match '^Score Explorer(?:$|[ (])' -or $_.MainBinaryName -eq 'score-explorer.exe' }
        }
    }
}

function Assert-Installed([string] $Version) {
    $entries = @(Get-InstallEntries)
    if ($entries.Count -ne 1) {
        $paths = ($entries | ForEach-Object { $_.PSPath }) -join ', '
        throw "Expected one Windows uninstall entry. Found $($entries.Count). $paths"
    }
    $entry = $entries[0]
    if ($entry.DisplayVersion -ne $Version -or $entry.InstallLocation.Trim('"').TrimEnd('\') -ne $installPath) {
        throw "Expected $Version in $installPath. Registered $($entry.DisplayVersion) at $($entry.InstallLocation)."
    }
    if (-not $entry.PSPath.Contains('HKEY_CURRENT_USER') -or $entry.UninstallString.Trim('"') -ne (Join-Path $installPath 'uninstall.exe')) {
        throw "The current-user uninstall entry does not point to the original installation. $($entry.PSPath)"
    }
    $versionInfo = [Diagnostics.FileVersionInfo]::GetVersionInfo($binary)
    $binaryVersion = '{0}.{1}.{2}' -f $versionInfo.ProductMajorPart, $versionInfo.ProductMinorPart, $versionInfo.ProductBuildPart
    if ($binaryVersion -ne $Version -or -not (Test-Path -LiteralPath (Join-Path $installPath 'uninstall.exe') -PathType Leaf)) {
        throw "Expected the $Version app binary and uninstaller in $installPath. Found binary version $binaryVersion."
    }
    foreach ($path in $knownInstallPaths) {
        if (Test-Path -LiteralPath (Join-Path $path 'score-explorer.exe') -PathType Leaf) {
            throw "Found a second installation in $path."
        }
    }
    Write-Host "Verified one Windows installation of $Version in $installPath."
}

function Install-App([string] $Installer, [switch] $FirstInstall) {
    # NSIS requires /D= to be the final argument and its value to be unquoted.
    $arguments = '/S /NS'
    if ($FirstInstall) {
        $arguments += " /D=$installPath"
    }
    $installerProcess = Start-Process -FilePath $Installer -ArgumentList $arguments -PassThru -WindowStyle Hidden
    if (-not $installerProcess.WaitForExit(180000)) {
        throw "Installer timed out. $Installer"
    }
    if ($installerProcess.ExitCode -ne 0) {
        throw "Installer returned $($installerProcess.ExitCode). $Installer"
    }
}

function Start-App([string] $Program = $binary) {
    # The test needs a real, visible Windows main window to send CloseMainWindow.
    $started = Start-Process -FilePath $Program -PassThru -WorkingDirectory (Split-Path -Parent $Program)
    Start-Sleep -Seconds 4
    $started.Refresh()
    Write-Host "Desktop process $($started.Id) title $($started.MainWindowTitle) handle $($started.MainWindowHandle) exit code $($started.ExitCode)"
    Write-Host "Profile present $(Test-Path -LiteralPath $database)"
    Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
        Where-Object { $_.ParentProcessId -eq $started.Id } |
        ForEach-Object { Write-Host "WebView host $($_.ProcessId) with test port $($_.CommandLine.Contains('--remote-debugging-port'))" }
    if ($started.HasExited) {
        Get-WinEvent -LogName Application -MaxEvents 15 | Where-Object { $_.Message -match 'score-explorer' } |
            ForEach-Object { Write-Host $_.Message }
        throw "App exited before its UI was ready."
    }
    return $started
}

function Invoke-WebView([string] $Action, [string] $Version) {
    & node $driver $Action $Version $debugPort $testDependencies $gameSource
    if ($LASTEXITCODE -ne 0) {
        throw "Desktop UI check '$Action' failed on $Version."
    }
}

function Close-App([Diagnostics.Process] $Process) {
    $Process.Refresh()
    if (-not $Process.CloseMainWindow()) {
        throw "Could not send Windows' normal close request to Score Explorer (PID $($Process.Id))."
    }
    if (-not $Process.WaitForExit(45000)) {
        throw "Score Explorer remained open after the normal close request (PID $($Process.Id))."
    }
}

function Seed-Library {
    if (-not (Test-Path -LiteralPath $database -PathType Leaf)) {
        throw "The old app did not create the SQLite library at $database."
    }
    @'
import hashlib
import json
import sqlite3
import sys

database, game_source = sys.argv[1:]
def encode(data):
    return json.dumps(data, separators=(",", ":"))

map_hash = "0123456789abcdef0123456789abcdef"
score = {
    "id": "upgrade-test-score", "mapHash": map_hash, "player": "Upgrade Alias",
    "date": "2025-01-07T13:46:54Z", "mode": 0, "title": "Upgrade Test Song",
    "artist": "Upgrade Test Artist", "difficulty": "Hard", "mapper": "Upgrade Test Mapper",
    "mods": 0, "modsJson": "", "n300": 100, "n100": 0, "n50": 0, "misses": 0,
    "nGeki": 0, "nKatu": 0, "combo": 100, "maxCombo": 100, "rawScore": 1750000,
    "accuracy": 100, "fc": True, "ss": True, "stars": 3.1, "pp": 121.0,
    "fcPp": 121.0, "source": "stable", "status": "Ready", "hasArtwork": False,
    "calculationVersion": "rosu-pp 4.0.1 / stable / policy-2",
}
calculation_input = [map_hash, 0, 0, "", False, 1750000, 100, 100, 0, 0, 0, 0, 0, None]
input_key = hashlib.md5(encode(calculation_input).encode("ascii")).hexdigest()
cached = {"result": {"stars": 3.1, "pp": 142.25, "fcPp": 142.25, "maxCombo": 100, "fc": True}, "status": "Ready"}
with sqlite3.connect(database, timeout=20) as db:
    db.execute("INSERT INTO scores(id,data) VALUES(?,?)", (score["id"], encode(score)))
    db.execute("INSERT INTO calculator_results VALUES(?,?,?,?)",
               (score["id"], "lazer-2026-rust-ba174151-policy1", input_key, encode(cached)))
    db.execute("INSERT OR REPLACE INTO metadata VALUES('game_sources',?)",
               (encode([{"kind": "stable", "root": game_source, "songs": None}]),))
    db.execute("INSERT OR REPLACE INTO metadata VALUES('imported_at','2025-01-07T13:47:00Z')")
'@ | & python - $database $gameSource
    if ($LASTEXITCODE -ne 0) {
        throw 'Could not seed the old app library.'
    }
}

function Test-PackagedReader([string] $Folder = $installPath) {
    $runtime = Join-Path $Folder 'Score Explorer.runtime'
    $node = Join-Path $runtime 'node.exe'
    & $node $driver 'reader' $runtime $env:RUNNER_TEMP
    if ($LASTEXITCODE -ne 0) {
        throw 'The upgraded app could not run the packaged Node.js and Realm reader.'
    }
}

function Wait-ForUpdate([switch] $Restart, [int] $PreviousProcessId) {
    $deadline = [DateTime]::UtcNow.AddMinutes(3)
    $settledAt = $null
    do {
        $runningApps = @(Get-Process -Name 'score-explorer' -ErrorAction SilentlyContinue)
        if (-not $Restart -and $runningApps.Count -gt 0) {
            throw 'Score Explorer reopened during its update on close.'
        }
        $entries = @(Get-InstallEntries)
        if ($entries.Count -eq 1 -and $entries[0].DisplayVersion -eq '0.12.1') {
            if ($Restart -and $runningApps.Count -eq 1 -and $runningApps[0].Id -ne $PreviousProcessId) {
                if ($runningApps[0].Path -ne $binary) { throw 'The relaunched app has a different installation path.' }
                return $runningApps[0]
            }
            if (-not $settledAt) { $settledAt = [DateTime]::UtcNow }
            if (-not $Restart -and ([DateTime]::UtcNow - $settledAt).TotalSeconds -ge 8) { return }
        } else {
            $settledAt = $null
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "The $Mode update to 0.12.1 did not complete. Current uninstall entries: $($entries.DisplayVersion -join ', ')"
}

$existingPaths = @($installPath, $dataPath) + $knownInstallPaths
if ((Get-Process -Name 'score-explorer' -ErrorAction SilentlyContinue) -or @(Get-InstallEntries).Count -or
    ($existingPaths | Where-Object { Test-Path -LiteralPath $_ })) {
    throw 'This runner already has a Score Explorer installation or user profile.'
}
$required = @($previous, $final)
if ($Mode -ne 'Direct') { $required += $manifest }
foreach ($path in $required) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing upgrade fixture $path." }
}
$previousHash = '315f7b919512b3b8fd8d707f4a280995781903ee5f58d20c06e90cb4930896f2'
if ((Get-FileHash -LiteralPath $previous -Algorithm SHA256).Hash -ne $previousHash) {
    throw 'The 0.12.0 installer differs from the official released asset.'
}
if ($Mode -ne 'Direct' -and (Get-Content -Raw -LiteralPath $manifest | ConvertFrom-Json).version -ne '0.12.1') {
    throw 'The update manifest must advertise 0.12.1.'
}

& npm install --prefix $testDependencies --no-audit --no-fund --ignore-scripts 'playwright-core@1.58.2'
if ($LASTEXITCODE -ne 0) { throw 'Could not install the test driver.' }
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$debugPort --disable-gpu"
# Hosted Windows runs elevated. WebView2 ignores HKCU and environment overrides
# there. Scope the test flag to the app executable in this disposable VM.
if ($env:RUNNER_ENVIRONMENT -eq 'github-hosted') {
    $webViewPolicy = 'HKLM:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
    if (-not (Test-Path -LiteralPath $webViewPolicy)) {
        New-Item -Path $webViewPolicy -Force | Out-Null
    }
    New-ItemProperty -LiteralPath $webViewPolicy -Name 'score-explorer.exe' -PropertyType String -Value $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS | Out-Null
}

Write-Host 'Installing the official 0.12.0 release at a custom path.'
Install-App $previous -FirstInstall
Assert-Installed '0.12.0'
$oldApp = Start-App
Invoke-WebView 'ready' '0.12.0'
Seed-Library
Invoke-WebView 'seed' '0.12.0'
Close-App $oldApp

$upgradedApp = $null
if ($Mode -eq 'Direct') {
    Write-Host 'Upgrading directly with the 0.12.1 release installer.'
    Install-App $final
} else {
    # Exercise the actual published 0.12.0 updater in the seeded profile.
    $updates = Join-Path $dataPath 'updates'
    New-Item -ItemType Directory -Path $updates -Force | Out-Null
    $stagedManifest = Join-Path $updates 'latest.json'
    $stagedInstaller = Join-Path $updates 'update.exe'
    if ($Mode -ne 'Live') {
        Copy-Item -LiteralPath $manifest -Destination $stagedManifest
        Copy-Item -LiteralPath $final -Destination $stagedInstaller
    }
    if ($Mode -eq 'Reject') {
        # Modifying the cached copy leaves the release fixture intact.
        [IO.File]::AppendAllText($stagedInstaller, 'Upgrade test tamper marker')
    }
    $updaterApp = Start-App
    switch ($Mode) {
        { $_ -in 'OnClose', 'Live' } {
            $action = if ($Mode -eq 'Live') { 'live' } else { 'queue' }
            Invoke-WebView $action '0.12.0'
            if ($Mode -eq 'Live' -and (Get-FileHash -LiteralPath $stagedInstaller).Hash -ne (Get-FileHash -LiteralPath $final).Hash) {
                throw 'The app downloaded different installer bytes.'
            }
            Assert-Installed '0.12.0'
            Write-Host 'Closing the app normally to trigger the queued update.'
            Close-App $updaterApp
            Wait-ForUpdate
        }
        'Restart' {
            Invoke-WebView 'restart' '0.12.0'
            $upgradedApp = Wait-ForUpdate -Restart -PreviousProcessId $updaterApp.Id
        }
        'Reject' {
            Invoke-WebView 'reject' '0.12.0'
            if ((Test-Path -LiteralPath $stagedInstaller) -or (Test-Path -LiteralPath $stagedManifest)) {
                throw 'The app did not clear the invalid staged update.'
            }
            Close-App $updaterApp
            Start-Sleep -Seconds 8
            Assert-Installed '0.12.0'
            Write-Host 'The tampered update was rejected and the previous installation is intact.'
            return
        }
    }
}

Assert-Installed '0.12.1'
Test-PackagedReader
if (-not $upgradedApp) { $upgradedApp = Start-App }
$check = if ($Mode -in 'OnClose', 'Live') { 'remembered' } else { 'preserved' }
Invoke-WebView $check '0.12.1'
Close-App $upgradedApp
Assert-Installed '0.12.1'
if ($Mode -eq 'Direct') {
    # The extracted app must remain portable even alongside a registered install.
    $zip = Join-Path $assets 'osu-score-explorer-0.12.1-windows-x64-portable.zip'
    $portable = Join-Path $assets 'Score Explorer'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $assets)
    Test-PackagedReader $portable
    $name = 'Score Explorer.exe'
    New-ItemProperty -LiteralPath $webViewPolicy -Name $name -PropertyType String -Value $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS | Out-Null
    $app = Start-App (Join-Path $portable $name)
    Invoke-WebView 'portable' '0.12.1'
    Close-App $app
    Assert-Installed '0.12.1'
}
Write-Host "The $Mode upgrade passed."
