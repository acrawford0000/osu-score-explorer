// Independent packaging check for the version-bound Minisign files from Tauri CLI.
// The app itself uses tauri-plugin-updater for all verification and installation.
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const config = require('../src-tauri/tauri.conf.json');
const { pubkey, endpoints } = config.plugins.updater;

async function download(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(120000) });
  assert.equal(response.status, 200, url);
  return Buffer.from(await response.arrayBuffer());
}

async function main(directory, published) {
  const manifest = fs.readFileSync(path.join(directory, 'latest.json'));
  const { version, platforms } = JSON.parse(manifest);
  assert.equal(version, config.version);
  const { url, signature } = platforms['windows-x86_64'];
  const name = 'osu-score-explorer-' + version + '-windows-x64-setup.exe';
  assert.equal(
    url,
    'https://github.com/acrawford0000/osu-score-explorer/releases/download/v' +
      version +
      '/' +
      name,
  );
  const file = path.join(directory, name);
  assert.equal(fs.readFileSync(file + '.sig', 'utf8').trim(), signature);
  const key = Buffer.from(Buffer.from(pubkey, 'base64').toString().split('\n')[1], 'base64');
  const pk = crypto.createPublicKey({
    format: 'der',
    type: 'spki',
    key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), key.subarray(10)]),
  });
  const lines = Buffer.from(signature, 'base64').toString().split('\n');
  const sig = Buffer.from(lines[1], 'base64');
  assert(sig.subarray(2, 10).equals(key.subarray(2, 10)), 'Signing key ID mismatch');
  assert.equal(sig.subarray(0, 2).toString(), 'ED');
  const signed = lines[2].replace('trusted comment: ', '');
  assert(signed.split('\t').includes('version:' + version), 'Version missing from signature');
  const installer = fs.readFileSync(file);
  const digest = crypto.createHash('blake2b512').update(installer).digest();
  assert(crypto.verify(null, digest, pk, sig.subarray(10)), 'Invalid installer signature');
  const verifyComment = (text) =>
    crypto.verify(
      null,
      Buffer.concat([sig.subarray(10), Buffer.from(text)]),
      pk,
      Buffer.from(lines[3], 'base64'),
    );
  assert(verifyComment(signed), 'Invalid version signature');
  assert(!verifyComment(signed + '0'), 'Changed comment was accepted');
  if (published) {
    assert((await download(endpoints[0])).equals(manifest), 'Published feed differs from build');
    assert((await download(url)).equals(installer), 'Published setup differs from build');
  }
  console.log(
    'Verified ' + (published ? 'published' : 'local') + ' installer and signed version ' + version,
  );
}

main(process.argv[2], process.argv[3] === '--published').catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
