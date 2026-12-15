const assert = require('node:assert/strict');
const path = require('node:path');
const fs = require('node:fs');
const { spawnSync } = require('node:child_process');
const { setTimeout: delay } = require('node:timers/promises');

const fixture = {
  scoreId: 'upgrade-test-score',
  song: 'Upgrade Test Song',
  search: 'Upgrade Test Song',
  savedSearch: 'Upgrade test saved search',
  account: { id: 91234567, name: 'Upgrade Test Account', aliases: ['Upgrade Alias'] },
};

async function until(check, message, timeout = 20000) {
  const deadline = Date.now() + timeout;
  let lastError;
  do {
    try {
      const result = await check();
      if (result) return result;
    } catch (error) {
      lastError = error;
    }
    await delay(200);
  } while (Date.now() < deadline);
  throw new Error(message, { cause: lastError });
}

async function connect(port, dependencies, version, action) {
  const { chromium } = require(path.join(dependencies, 'node_modules', 'playwright-core'));
  const endpoint = 'http://127.0.0.1:' + port;
  const websocket = await until(
    async () => {
      const response = await fetch(endpoint + '/json/version', {
        signal: AbortSignal.timeout(1000),
      });
      return (await response.json()).webSocketDebuggerUrl;
    },
    'WebView2 did not start its CDP endpoint.',
    22000,
  );
  const browser = await chromium.connectOverCDP(websocket, { timeout: 15000 });
  const page = await until(
    () =>
      browser
        .contexts()
        .flatMap((context) => context.pages())
        .find((candidate) =>
          /^(?:https?:\/\/tauri\.localhost|tauri:\/\/localhost)(?:\/|$)/.test(candidate.url()),
        ),
    'The Tauri app was missing from the WebView2 targets.',
  );
  page.setDefaultTimeout(15000);
  await page.getByRole('button', { name: 'Toggle light or dark theme' }).waitFor();
  assert.equal(await native(page, 'plugin:app|version'), version, 'Running app version');
  if (['ready', 'seed', 'preserved', 'remembered'].includes(action)) {
    assert.equal(
      await page.locator('.sidebar-footer b').textContent(),
      version,
      'Displayed app version',
    );
  }
  return page;
}

function native(page, command, args = {}) {
  return page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), {
    command,
    args,
  });
}

async function verifyLibrary(page, gameSource) {
  const library = await page.evaluate(async () => {
    const result = await window.__TAURI_INTERNALS__.invoke('load_library');
    if (result instanceof ArrayBuffer || Array.isArray(result)) {
      return JSON.parse(new TextDecoder().decode(new Uint8Array(result)));
    }
    return result; // 0.11.0 returned an object.
  });
  assert.equal(library.calculator, 'lazer', 'Selected PP calculator');
  assert.equal(library.importedAt, '2025-01-07T13:47:00Z', 'Last import timestamp');
  assert.deepEqual(
    library.gameSources,
    [{ kind: 'stable', root: gameSource, songs: null }],
    'Import configuration',
  );
  assert.equal(library.scores.length, 1, 'Number of stored scores');
  const [score] = library.scores;
  assert.equal(score.id, fixture.scoreId, 'Score identity');
  assert.equal(score.title, fixture.song, 'Song metadata');
  assert.equal(score.rawScore, 1750000, 'Raw score');
  assert.equal(score.status, 'Ready', 'Cached calculation status');
  assert.equal(score.pp, 142.25, 'Cached lazer PP');
  assert.equal(score.playerId, fixture.account.id, 'Score account link');
  assert.deepEqual(
    await native(page, 'list_player_account_links'),
    [fixture.account],
    'Manual account links',
  );
  await page.getByRole('heading', { name: fixture.song, exact: true }).waitFor();
}

async function verifyPreferences(page) {
  const searchBox = page.getByRole('textbox', { name: 'Search scores', exact: true });
  assert.equal(await searchBox.inputValue(), fixture.search, 'Restored active search');
  assert.equal(await page.locator('html').getAttribute('data-theme'), 'light', 'Restored theme');
  const saved = page.getByRole('combobox', { name: 'Saved searches' });
  const option = saved.locator('option').filter({ hasText: fixture.savedSearch });
  assert.equal(await option.count(), 1, 'Restored saved search');
  await searchBox.fill('missing song');
  await saved.selectOption({ label: fixture.savedSearch });
  assert.equal(
    await searchBox.inputValue(),
    fixture.search,
    'Restored saved search can be applied',
  );
}

async function seed(page, gameSource) {
  await page.evaluate(() => localStorage.setItem('sx-update-mode', 'manual'));
  await native(page, 'save_player_account', { account: fixture.account });
  await page.reload();
  await verifyLibrary(page, gameSource);
  await page.getByRole('button', { name: 'Toggle light or dark theme' }).click();
  await page.getByRole('textbox', { name: 'Search scores', exact: true }).fill(fixture.search);
  await page.getByRole('button', { name: 'Save search', exact: true }).click();
  await page.getByLabel('Search name', { exact: true }).fill(fixture.savedSearch);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await verifyPreferences(page);
  await page.evaluate(() => localStorage.setItem('sx-update-mode', 'manual'));
}

async function queue(page) {
  await page.getByText('Verified and ready to install', { exact: true }).waitFor();
  await page.getByRole('checkbox', { name: 'Remember my choice' }).check();
  await page.getByRole('button', { name: 'Update when I close', exact: true }).click();
  await page.getByText('Will update when you close Score Explorer', { exact: true }).waitFor();
  await page.waitForFunction(() => localStorage.getItem('sx-update-on-close') === 'true');
}

async function restart(page) {
  await page.getByText('Verified and ready to install', { exact: true }).waitFor();
  const button = page.getByRole('button', { name: 'Restart and update', exact: true });
  await button.click().catch((error) => {
    if (!page.isClosed() && !/Target page, context or browser has been closed/.test(error.message))
      throw error;
  });
}

async function verifyRejection(page) {
  await page.getByRole('button', { name: 'Library & settings', exact: true }).click();
  await page
    .getByRole('alert')
    .filter({ hasText: /update could not be verified/i })
    .waitFor();
  assert.equal(
    await page.getByRole('button', { name: 'Restart and update', exact: true }).count(),
    0,
  );
  assert.equal(
    await page.getByRole('button', { name: 'Update when I close', exact: true }).count(),
    0,
  );
}

async function verifyRemembered(page) {
  await page.getByRole('button', { name: 'Library & settings', exact: true }).click();
  const checkbox = page.getByRole('checkbox', { name: 'Always update when I close', exact: true });
  await checkbox.waitFor();
  assert.equal(await checkbox.isChecked(), true, 'Update-on-close option in Library & settings');
  assert.equal(await page.evaluate(() => localStorage.getItem('sx-update-on-close')), 'true');
}

async function verifyPackagedReader(runtime, temp) {
  const Realm = require(path.join(runtime, 'node_modules', 'realm'));
  const root = fs.mkdtempSync(path.join(temp, 'score-explorer-reader-'));
  const snapshot = path.join(root, 'client.realm');
  const output = path.join(root, 'export.json');
  const realm = await Realm.open({
    path: snapshot,
    schemaVersion: 1,
    schema: [
      {
        name: 'Score',
        properties: {
          ID: 'string',
          Date: 'date',
          Ruleset: 'string',
          Statistics: 'string',
          IsLegacyScore: 'bool',
          Mods: 'string',
          BeatmapHash: 'string',
        },
      },
      { name: 'Beatmap', properties: { Hash: 'string' } },
    ],
  });
  realm.close();
  const reader = spawnSync(
    process.execPath,
    [path.join(runtime, 'import-lazer.cjs'), snapshot, root, output],
    {
      encoding: 'utf8',
      timeout: 20000,
      windowsHide: true,
    },
  );
  if (reader.error) throw reader.error;
  assert.equal(reader.status, 0, reader.stderr);
  const exported = JSON.parse(fs.readFileSync(output, 'utf8'));
  assert.equal(exported.schema, 1, 'Packaged reader opened the Realm fixture');
  assert.deepEqual(exported.rows, [], 'Reader output from an empty score library');
}

async function main() {
  const [action, version, port, dependencies, gameSource] = process.argv.slice(2);
  if (action === 'reader') {
    await verifyPackagedReader(version, port); // Arguments are the runtime and temporary directory.
    console.log('Verified the installed Node.js and Realm reader.');
    return;
  }
  const page = await connect(port, dependencies, version, action);
  if (action === 'seed') {
    await seed(page, gameSource);
  } else if (action !== 'ready') {
    await verifyLibrary(page, gameSource);
    await verifyPreferences(page);
    if (action === 'portable') {
      assert.equal((await native(page, 'update_startup')).installed, false);
      await page.getByRole('button', { name: 'Library & settings', exact: true }).click();
      const settings = page.locator('#app-updates');
      await settings.getByText(/Portable \/ standalone/).waitFor();
      assert.equal(await settings.locator('select').inputValue(), 'manual');
      assert.equal(await settings.locator('option[value="automatic"]').count(), 0);
    }
    if (action === 'live') {
      await page.getByRole('button', { name: 'Library & settings', exact: true }).click();
      await page.getByRole('button', { name: 'Check for updates', exact: true }).click();
      const button = page.getByRole('button', { name: 'Download update', exact: true });
      await button.waitFor({ timeout: 35000 });
      await button.click();
      await page
        .getByText('Verified and ready to install', { exact: true })
        .waitFor({ timeout: 120000 });
    }
    if (action === 'queue' || action === 'live') await queue(page);
    if (action === 'restart') await restart(page);
    if (action === 'reject') await verifyRejection(page);
    if (action === 'remembered') await verifyRemembered(page);
  }
  console.log('Verified the app UI for', version, '(' + action + ').');
}

// Disconnect the test client without closing the native app window or its browser.
main().then(
  () => process.exit(0),
  (error) => {
    console.error(error);
    process.exit(1);
  },
);
