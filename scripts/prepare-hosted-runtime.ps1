# Restore only the native files omitted by npm ci --ignore-scripts.
# Refuse to replace a pre-existing developer runtime.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$inputs = Get-Content "$PSScriptRoot/windows-build-inputs.json" -Raw | ConvertFrom-Json
$runtime = Join-Path $root 'runtime'
$node = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
$realm = Get-Content "$runtime/node_modules/realm/package.json" -Raw | ConvertFrom-Json
$nodeHash = (Get-FileHash -LiteralPath $node).Hash
Write-Host "Selected Node SHA-256 $nodeHash and Realm $($realm.version)"
if ($realm.version -ne $inputs.realm -or $nodeHash -ne $inputs.nodeSha256) {
    throw 'Unexpected Node.js executable or Realm version. Check the pinned Windows build inputs.'
}
if ((Test-Path -LiteralPath "$runtime/node.exe") -or (Test-Path -LiteralPath "$runtime/node_modules/realm/prebuilds/node/realm.node")) {
    throw 'Use a fresh checkout and install runtime dependencies with --ignore-scripts.'
}
$temp = [IO.Directory]::CreateTempSubdirectory('score-explorer-reader-').FullName
try {
    $archive = Join-Path $temp 'realm.tar.gz'
    $version = $inputs.realm
    Invoke-WebRequest "https://static.realm.io/realm-js-prebuilds/$version/realm-v$version-napi-v6-win32-x64.tar.gz" -OutFile $archive
    if ((Get-FileHash -LiteralPath $archive).Hash -ne $inputs.realmArchiveSha256) {
        throw 'Unexpected Realm archive digest.'
    }
    tar.exe -xzf $archive -C $temp prebuilds/node/realm.node
    if ($LASTEXITCODE -or (Get-FileHash "$temp/prebuilds/node/realm.node").Hash -ne $inputs.realmBindingSha256) {
        throw 'Unexpected Windows Realm binding.'
    }
    $bindingDir = Join-Path $runtime 'node_modules/realm/prebuilds/node'
    [void][IO.Directory]::CreateDirectory($bindingDir)
    Copy-Item -LiteralPath "$temp/prebuilds/node/realm.node" -Destination $bindingDir
    Copy-Item -LiteralPath $node -Destination "$runtime/node.exe"
    & $node "$PSScriptRoot/prepare-windows-runtime.mjs"
    if ($LASTEXITCODE) { throw 'Runtime staging failed.' }
    $stage = Join-Path $root 'src-tauri/release-runtime'
    $info = Get-Content "$stage/RUNTIME.json" -Raw | ConvertFrom-Json
    if ($info.node -ne "v$($inputs.node)" -or (Get-FileHash "$stage/NODE-LICENSE.txt").Hash -ne $inputs.nodeLicenseSha256) {
        throw 'Unexpected version or license for Node.js.'
    }
} finally {
    # Limit cleanup to the dedicated temporary directory created by this run.
    $owned = Get-Item -LiteralPath $temp -Force
    if ($owned.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $owned.Name.StartsWith('score-explorer-reader-') -and -not $owned.LinkType) {
        Remove-Item -LiteralPath $owned.FullName -Force -Recurse
    }
}
