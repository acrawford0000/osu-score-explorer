# Run with PowerShell 7 after building the Windows x64 release bundle.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$NotesFile,
    [string]$KeyDirectory = (Join-Path $HOME '.tauri/score-explorer')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = (Get-Content "$root/package.json" -Raw | ConvertFrom-Json).version
$config = Get-Content "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
$target = "$root/src-tauri/target/release"
$binary = "$target/score-explorer.exe"
if ($version -ne $config.version -or $version -ne (Get-Item $binary).VersionInfo.ProductVersion) {
    throw 'Package, app or executable version mismatch.'
}
if ($config.plugins.updater.pubkey -cne (Get-Content "$KeyDirectory/updater.key.pub" -Raw).Trim()) {
    throw 'The signing key does not match the configured updater key.'
}
$notes = (Get-Content -LiteralPath $NotesFile -Raw -Encoding utf8).Trim()
$dir = [IO.Directory]::CreateDirectory($OutputDirectory).FullName
$base = "osu-score-explorer-$version-windows-x64"
$setup = Join-Path $dir "$base-setup.exe"
$portable = Join-Path $dir "$base-portable.zip"
if (Test-Path -LiteralPath $setup) { throw 'Use a fresh output directory for each build.' }
Copy-Item -LiteralPath "$target/bundle/nsis/Score Explorer_$($version)_x64-setup.exe" -Destination $setup
$previousPassword = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
try {
    $secret = Get-Content "$KeyDirectory/password.dpapi" | ConvertTo-SecureString
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Net.NetworkCredential]::new('', $secret).Password
    & "$root/node_modules/.bin/tauri.cmd" signer sign --private-key-path "$KeyDirectory/updater.key" --app-version $version $setup | Out-Null
    if ($LASTEXITCODE) { throw 'Signing failed.' }
} finally {
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $previousPassword
}
$signature = (Get-Content -LiteralPath "$setup.sig" -Raw).Trim()
$manifest = [ordered]@{
    version = $version
    notes = $notes
    pub_date = [DateTime]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'")
    platforms = @{
        'windows-x86_64' = @{
            url = "https://github.com/acrawford0000/osu-score-explorer/releases/download/v$version/$base-setup.exe"
            signature = $signature
        }
    }
}
$manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$dir/latest.json" -Encoding utf8NoBOM
& node "$PSScriptRoot/verify-update.cjs" $dir
if ($LASTEXITCODE) { throw 'Update signature or release feed is invalid.' }
$stage = Join-Path $dir 'Score Explorer'
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -LiteralPath $binary -Destination "$stage/Score Explorer.exe"
Copy-Item -LiteralPath "$root/src-tauri/release-runtime" -Destination "$stage/Score Explorer.runtime" -Recurse
Copy-Item -LiteralPath "$root/licenses" -Destination "$stage/licenses" -Recurse
Copy-Item -LiteralPath "$root/LICENSE","$root/THIRD_PARTY_NOTICES.md" -Destination $stage
"Score Explorer $version for Windows

Launch Score Explorer.exe and keep Score Explorer.runtime beside it.
To update, download and extract the next portable ZIP into a new folder.
Your library and preferences are stored in your Windows user profile.

https://github.com/acrawford0000/osu-score-explorer/releases/latest" |
    Set-Content -LiteralPath "$stage/README.txt" -Encoding utf8NoBOM
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $portable, [IO.Compression.CompressionLevel]::Optimal, $true)
@($setup, $portable, "$setup.sig", "$dir/latest.json") | ForEach-Object {
    $hash = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $_)"
} | Set-Content -LiteralPath "$dir/SHA256SUMS.txt" -Encoding utf8NoBOM
Get-Content -LiteralPath "$dir/SHA256SUMS.txt"
