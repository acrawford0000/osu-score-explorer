#!/usr/bin/env bash
# From the repository root, after cargo build --locked --release for this variant.
# Requires Git, Bash, curl, tar and Node.js 22+ with npm on the build host.
set -euo pipefail
export REALM_DISABLE_ANALYTICS=1 COPYFILE_DISABLE=1
unset NODE_PATH NODE_OPTIONS
umask 022

die() { printf '%s\n' "$*" >&2; exit 1; }
variant=slint
title=Slint
first_run='Choose "Start a new library from stable or lazer".'
create='Start an empty library'
sources=Sources
save='Save folder'

# Hashes for the official Node.js distributions and the Realm N-API 6 prebuilds.
node_version=26.13.1
realm_version=20.2.0
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        target=linux-x64
        platform=linux-x64
        node_sha=518674de2b621728a5e4486f5fb3b7d2900bb3cc4aa97969edaa463db99f9778
        realm_sha=e80871c908f966c6e763ce57bf4ccb978e4e86073372fcde320e63e83f526938
        digest=(sha256sum)
        owners=(--owner=0 --group=0 --numeric-owner)
        desktop='Ubuntu 24.04 x64 or compatible Linux desktop with ALSA audio.'
        deps='libasound2t64 libx11-6 libxkbcommon0 libxkbcommon-x11-0 libdbus-1-3 fonts-dejavu-core fonts-noto-cjk'
        desktop="$desktop Use a desktop portal for folder selection and a Secret Service provider to save an API connection."
        install="On Ubuntu 24.04, install missing libraries with
  sudo apt install $deps"
        ;;
    Darwin-arm64)
        target=darwin-arm64
        platform=macos-arm64
        node_sha=aec2514ea1ceb2ba52455e9ec65986f6749a06dd759e5db2a72e6889668c9735
        realm_sha=0da6dc8ee864f4c381ed89068bf51aeb181822f0ab5aa615417c884c7d5ba437
        digest=(shasum -a 256)
        owners=(--uid 0 --gid 0 --uname root --gname wheel)
        desktop='Built for macOS 15 on Apple Silicon. This command-line build is not notarized.'
        install=''
        ;;
    *) die "Expected an x86_64 Linux or Apple Silicon macOS build host" ;;
esac

version=$(awk -F'"' '/^version = "/ {print $2; exit}' "$variant/Cargo.toml")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Unexpected package version"
name="score-explorer-$variant"
binary="$variant/target/release/$name"
[[ -x $binary && ! -L $binary ]] || die "Build $binary before packaging"
commit=$(git rev-parse --verify HEAD)
base="osu-$name-$version-$platform"
asset="$base-portable.tar.gz"
mkdir -p dist
[[ ! -e dist/$asset && ! -e dist/$asset.sha256 ]] || die "Output already exists for $base"
work=$(mktemp -d "${TMPDIR:-/tmp}/score-explorer.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
bundle="$work/$base"
runtime="$bundle/Score Explorer.runtime"
mkdir -p "$runtime" "$work/deps" "$work/check"
cp "$binary" "$bundle/$name"
chmod 755 "$bundle/$name"

fetch() {
    local url=$1 file=$2 expected=$3 actual
    curl --proto '=https' --fail --silent --show-error --location --retry 3 --max-time 180 "$url" -o "$file"
    actual=$("${digest[@]}" "$file")
    [[ ${actual%% *} == "$expected" ]] || die "SHA-256 mismatch for $url"
}

# Read only these tracked files from the release commit. Never copy the user's
# checkout, local runtime, build tree, database or existing node_modules.
git archive "$commit" LICENSE PRIVACY.md THIRD_PARTY_NOTICES.md licenses | tar -xf - -C "$bundle"
for file in package.json package-lock.json import-lazer.cjs statistics.cjs; do
    git show "$commit:runtime/$file" > "$runtime/$file"
done
cp "$runtime"/package*.json "$work/deps/"
npm ci --prefix "$work/deps" --ignore-scripts --no-audit --no-fund
node - "$work/deps/node_modules" "$runtime" "$realm_version" <<'JS'
const fs = require('node:fs');
const path = require('node:path');
const [src, dest, version] = process.argv.slice(2);
if (require(path.join(src, 'realm/package.json')).version !== version) {
  throw Error('Update the Realm binding pins for the new lockfile');
}
fs.cpSync(src, path.join(dest, 'node_modules'), {
  recursive: true,
  filter(file) {
    const key = path.relative(src, file);
    return key !== '.bin' && key !== 'realm/prebuilds';
  },
});
JS

node_dir="node-v$node_version-$target"
fetch "https://nodejs.org/dist/v$node_version/$node_dir.tar.gz" "$work/node.tgz" "$node_sha"
tar -xOf "$work/node.tgz" "$node_dir/bin/node" > "$runtime/node"
tar -xOf "$work/node.tgz" "$node_dir/LICENSE" > "$runtime/NODE-LICENSE.txt"
chmod 755 "$runtime/node"
fetch "https://static.realm.io/realm-js-prebuilds/$realm_version/realm-v$realm_version-napi-v6-$target.tar.gz" "$work/realm.tgz" "$realm_sha"
tar -xf "$work/realm.tgz" -C "$runtime/node_modules/realm" prebuilds/node/realm.node
cat > "$runtime/RUNTIME.json" <<EOF
{"node":"v$node_version","realm":"$realm_version","platform":"$platform"}
EOF

cat > "$bundle/README.txt" <<EOF
Score Explorer $title $version

$desktop
$install

Extract the entire archive. In a terminal, change to the extracted
$base folder, then run
  ./$name

Leave Score Explorer.runtime beside the executable. It contains Node.js
and the Realm reader used for lazer imports.

First run without a library? $first_run
If viewing an existing library, open Library & settings to copy it or
choose "$create" when available.
Under "$sources", add a stable folder with scores.db
or a lazer folder with client.realm. Choose "$save", then "Rescan all".
If the game is updating its files, close it before trying the scan again.

Your library and settings stay in your user profile. Keep databases and
screenshots private. The Windows updater and WebView sections of PRIVACY.md
apply to the Windows desktop edition. For manual updates, download a new
$title release and extract it to a new folder.

https://github.com/acrawford0000/osu-score-explorer/releases?q=$variant
Source https://github.com/acrawford0000/osu-score-explorer/tree/$commit
See LICENSE, THIRD_PARTY_NOTICES.md and the licenses included in this folder.
EOF

# Verify the archive layout and reader with a synthetic Realm outside the release.
# Only hosted packaging jobs need a desktop launch.
tar "${owners[@]}" -czf "$work/$asset" -C "$work" "$base"
tar -xzf "$work/$asset" -C "$work/check"
copy="$work/check/$base"
diff -qr "$bundle" "$copy"
"$copy/$name" --smoke-test
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
    if [[ $target == linux-x64 ]]; then
        xvfb-run -a "$copy/$name" --desktop-test
    else
        "$copy/$name" --desktop-test
    fi
fi
[[ -x $copy/$name && -x "$copy/Score Explorer.runtime/node" ]] || die "Executable permissions missing"
(
    cd "$copy/Score Explorer.runtime"
    ./node - "$work/fixture.realm" "$target" "$node_version" <<'JS'
const Realm = require('realm');
const [path, target, version] = process.argv.slice(2);
if (process.platform + '-' + process.arch !== target || process.versions.node !== version) {
  throw Error('Packaged Node.js target mismatch');
}
const realm = new Realm({path, schema: [
  {name: 'Beatmap', properties: {Hash: 'string'}},
  {name: 'Score', properties: {ID: 'int', Date: 'date', Ruleset: 'int',
    Statistics: 'string', IsLegacyScore: 'bool', Mods: 'string', BeatmapHash: 'string'}},
]});
realm.close();
process.exit(0);
JS
    ./node import-lazer.cjs "$work/fixture.realm" "$work" "$work/rows.json"
    ./node -e 'const data = require(process.argv[1]); if (data.rows.length || data.schema !== 0) process.exit(1)' "$work/rows.json"
)
(
    cd "$work"
    "${digest[@]}" "$asset" > "$asset.sha256"
    cat "$asset.sha256"
)
mv "$work/$asset" "$work/$asset.sha256" dist/
