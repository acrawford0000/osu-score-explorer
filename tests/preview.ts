// Development-only integration fixture. No game files or real exports are used.
import { demoScores } from '../src/lib/demo';
import { defaultFilters } from '../src/lib/model';
import type { DownloadBatch, DownloadOptions } from '../src/lib/backend';
import type { ReplayClient, ReplayDestination, ReplayLaunchers } from '../src/lib/replayActions';
const reusedIdentity = new URLSearchParams(location.search).get('identity') === 'reused';
// A declining player with two old targets. Keep dates relative so this demo
// continues to exercise the 30-day and 120-day ranges.
function retryFixture() {
  const make = (i: number, stars: number, days: number) => ({
    ...demoScores()[i % 8],
    id: `practice-${i}`,
    mapHash: `revision-${i}`,
    date: new Date(Date.now() - days * 86400000).toISOString(),
    stars,
    accuracy: 98,
    misses: 0,
    fc: true,
    mods: 0,
    combo: 1200,
    pp: 100,
    fcPp: 100,
    status: 'Ready',
    legacyOnlineId: '7',
  });
  return [
    ...Array.from({ length: 22 }, (_, i) => make(i, 6.7, 60 + i)),
    ...[4, 4.2, 4.4, 4.5, 4.7, 4.8].map((stars, i) => make(30 + i, stars, i + 1)),
    ...[4.6, 6.8].map((stars, i) => ({
      ...make(40 + i, stars, 0),
      title: i ? 'Former peak' : 'Comfortable favorite',
      date: '2020-05-10T02:00:00Z',
      misses: 1,
      fc: false,
      combo: 1130,
      fcPp: 125,
    })),
  ];
}
const scores = new URLSearchParams(location.search).has('retry')
  ? retryFixture()
  : Array.from({ length: 320 }, (_, batch) =>
      demoScores().map((s) => ({
        ...s,
        id: `${batch}:${s.id}`,
        hasArtwork: false,
        legacyOnlineId: '7',
      })),
    )
      .flat()
      .map((s, i) =>
        reusedIdentity
          ? {
              ...s,
              player: i % 3 === 0 ? 'Current Name' : 'Old Name',
              playerId: i % 3 === 0 ? 42 : 99,
              playerAliases: [i % 3 === 0 ? 'Current Name' : 'Old Name'],
              date: i % 3 === 1 ? '2018-06-01T00:00:00Z' : s.date,
            }
          : s,
      );
localStorage.setItem(
  'sx-filters',
  JSON.stringify({ ...defaultFilters, player: reusedIdentity ? 'Current Name' : 'Sample player' }),
);
if (new URLSearchParams(location.search).has('fresh')) localStorage.removeItem('sx-replay-folder');
const events: string[] = [];
const onlineFixture = new URLSearchParams(location.search).get('replays') === 'online';
const exportedReplays = new Set<string>();
const replayLaunchers: ReplayLaunchers = JSON.parse(
  localStorage.getItem('sx-preview-replay-launchers') ??
    '{"stable":null,"lazer":null,"preferred":"default"}',
);
function saveReplayLaunchers() {
  localStorage.setItem('sx-preview-replay-launchers', JSON.stringify(replayLaunchers));
  return { ...replayLaunchers };
}
let calculator = 'lazer';
let calculationOffset = 0;
let calcHold = '';
let scanPhase = new URLSearchParams(location.search).has('interrupted') ? 'interrupted' : 'idle';
let manualLinks: import('../src/lib/model').PlayerAccount[] = [];
const queuedCalculations = new URLSearchParams(location.search).get('calculations') === 'queued';
const downloadFixture = new URLSearchParams(location.search).get('downloads');
const holdDownloads = downloadFixture === 'active';
let downloadPaused = downloadFixture === 'paused';
let downloadStep = holdDownloads || downloadPaused ? 0 : -1;
let downloadBatch: DownloadBatch | null =
  downloadStep >= 0
    ? {
        songs: 'C:\\Games\\Paused Songs',
        player: 'name:sample player',
        playerLabel: 'Sample player',
        resumable: true,
        legacy: false,
      }
    : null;
let sources = [
  { kind: 'stable', root: 'C:\\Games\\osu!', songs: null },
  { kind: 'lazer', root: 'C:\\Games\\osu-lazer', songs: null },
];
const wav = new Uint8Array(44 + 160000);
wav.fill(128, 44);
const header = new DataView(wav.buffer);
for (const [offset, text] of [
  [0, 'RIFF'],
  [8, 'WAVEfmt '],
  [36, 'data'],
] as const)
  for (let i = 0; i < text.length; i++) wav[offset + i] = text.charCodeAt(i);
header.setUint32(4, wav.length - 8, true);
header.setUint32(16, 16, true);
header.setUint16(20, 1, true);
header.setUint16(22, 1, true);
header.setUint32(24, 8000, true);
header.setUint32(28, 8000, true);
header.setUint16(32, 1, true);
header.setUint16(34, 8, true);
header.setUint32(40, 160000, true);
const silentAudio =
  'data:audio/wav;base64,' + btoa(Array.from(wav, (b) => String.fromCharCode(b)).join(''));
const status = document.getElementById('test-status')!;
let inputEvents = 0;
let maxInputDelay = 0;
let longTasks = 0;
let monitoring = false;
function report() {
  status.textContent = `Synthetic ${scores.length} scores | inputs ${inputEvents} | max input delay ${maxInputDelay.toFixed(1)} ms | long tasks ${longTasks} | ${events.join(' → ')}`;
}
new PerformanceObserver((list) => {
  if (monitoring) longTasks += list.getEntries().length;
  report();
}).observe({ type: 'longtask', buffered: false });
document.addEventListener(
  'input',
  (e) => {
    monitoring = true;
    inputEvents++;
    maxInputDelay = Math.max(maxInputDelay, performance.now() - e.timeStamp);
    report();
  },
  true,
);
const update = new URLSearchParams(location.search).get('update');
const available = { version: '0.12.0', notes: 'Faster searches and new themes.', ready: false };
let cancelTransfer: (() => void) | undefined;
let notifyUpdate: ((event: { payload: string }) => void) | undefined;
Object.assign(window, {
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
  __TAURI_INTERNALS__: {
    transformCallback: (fn: typeof notifyUpdate) => {
      notifyUpdate = fn;
      return 1;
    },
    convertFileSrc: (path: string) => path,
    invoke: async (command: string, args: Record<string, unknown>) => {
      if (command === 'plugin:event|listen') return 1;
      if (command === 'update_startup')
        return {
          installed: !!update && update !== 'portable',
          release: update === 'ready' || update === 'busy' ? { ...available, ready: true } : null,
          warning: null,
        };
      if (command === 'check_update') {
        events.push(command);
        report();
        if (update === 'offline') throw new Error('Offline');
        return update && update !== 'current' ? available : null;
      }
      if (command === 'discard_update') return;
      if (command === 'cancel_update_download') {
        cancelTransfer?.();
        events.push(command);
        report();
        return;
      }
      if (command === 'download_update') {
        if (update === 'slow')
          await new Promise<void>((_, reject) => {
            cancelTransfer = () => reject(new Error('Download cancelled.'));
          });
        events.push(command);
        report();
        if (update === 'metered' && args.automatic) return null;
        if (update === 'invalid') throw new Error('Signature verification failed.');
        return { ...available, ready: true };
      }
      if (command === 'restart_and_update' && update === 'busy') {
        notifyUpdate?.({ payload: 'Finish or pause active work before updating.' });
        return;
      }
      if (['schedule_update', 'restart_and_update', 'open_releases'].includes(command)) {
        events.push(command + (command === 'schedule_update' ? String(args.scheduled) : ''));
        report();
        return;
      }
      if (command === 'open_osu_api_settings' || command === 'open_score_page') return;
      if (command === 'restore_api_connection')
        return {
          connected: new URLSearchParams(location.search).has('savedApi'),
          saved: new URLSearchParams(location.search).has('savedApi'),
          clientId: new URLSearchParams(location.search).has('savedApi') ? '12345' : '',
          message: '',
        };
      if (command === 'connect_online_replays')
        return {
          connected: true,
          saved: true,
          clientId: (args.credentials as { clientId: string }).clientId,
          message: '',
        };
      if (command === 'disconnect_online_replays')
        return { connected: false, saved: true, clientId: '12345', message: '' };
      if (command === 'forget_api_connection')
        return { connected: false, saved: false, clientId: '', message: '' };
      if (command === 'check_online_replay') {
        const id = String(args.id);
        if (new URLSearchParams(location.search).has('failedReplay') && id.startsWith('0:'))
          throw new Error('Online score details do not match the imported score');
        const available = Number(id.split(':')[0]) % 2 === 0;
        return {
          id,
          state: available ? 'available' : 'unavailable',
          message: available
            ? 'Online replay available'
            : 'No online replay is available for this score',
          retryAfter: null,
        };
      }
      if (command === 'startup_retry_list')
        return new URLSearchParams(location.search).has('openRetries');
      if (command === 'list_player_account_links') return manualLinks;
      if (command === 'scan_progress')
        return {
          phase: scanPhase,
          folder: 1,
          folders: 1,
          stage: 'Indexing files',
          processed: 502,
          total: 1070,
          workers: 4,
        };
      if (command === 'discard_interrupted_import') {
        scanPhase = 'idle';
        return;
      }
      if (command === 'control_import') {
        scanPhase =
          args.action === 'pause' ? 'paused' : args.action === 'cancel' ? 'cancelling' : 'running';
        return;
      }
      if (command === 'control_calculations') {
        calcHold = args.action === 'pause' ? 'paused' : args.action === 'cancel' ? 'cancelled' : '';
        return;
      }
      if (command === 'prioritize_calculations') return;
      if (command === 'calculation_status') {
        const updates =
          !calcHold && queuedCalculations
            ? scores
                .slice(calculationOffset, Math.min(calculationOffset + 1000, 3001))
                .map((s) => ({ ...s, pp: 777, stars: 7.77, fcPp: 888 }))
            : [];
        calculationOffset += updates.length;
        return {
          running: !calcHold && queuedCalculations && calculationOffset < 3001,
          phase: calcHold || (queuedCalculations && calculationOffset < 3001 ? 'running' : 'idle'),
          workers: 4,
          difficultyCalculations: calculationOffset,
          processed: calculationOffset,
          total: queuedCalculations ? 3001 : 0,
          calculated: calculationOffset,
          unavailable: 0,
          message: queuedCalculations
            ? `Synthetic calculations delivered ${calculationOffset}/3001`
            : '',
          updates,
        };
      }
      if (command === 'start_calculations') return;
      if (command === 'refresh_player_identity')
        return {
          accounts: reusedIdentity
            ? [
                { id: 42, name: 'Current Name', aliases: ['Current Name', 'Old Name'] },
                { id: 99, name: 'Old Name', aliases: ['Old Name'] },
              ]
            : [],
          assignments: reusedIdentity ? scores.map((s, i) => [s.id, i % 3 === 2 ? 99 : 42]) : [],
        };
      if (command === 'select_calculator') calculator = String(args.calculator);
      if (command === 'download_status') {
        if (downloadStep >= 0 && !downloadPaused && !holdDownloads) downloadStep++;
        const done = downloadStep >= 5;
        return {
          batch: downloadBatch && { ...downloadBatch, resumable: !done },
          running: downloadStep >= 0 && !done && !downloadPaused,
          phase: downloadPaused
            ? 'paused'
            : done
              ? 'finished'
              : downloadStep >= 0
                ? 'downloading'
                : '',
          message: downloadPaused
            ? 'Download queue paused. Resume when ready.'
            : done
              ? '1 map revision ready'
              : downloadStep >= 0
                ? 'Downloading mapset 5 without video…'
                : '',
          total: downloadStep < 0 ? 0 : 1,
          completed: done ? 1 : 0,
          pending: done || downloadStep < 0 ? 0 : 1,
          unavailable: 0,
          bytes: done ? 0 : 1048576,
          totalBytes: 2097152,
          installedSets: done ? 1 : 0,
          activeDownloads: downloadStep >= 0 && !done && !downloadPaused ? 3 : 0,
          downloadedSets: done ? 1 : 0,
          updates:
            downloadStep === 5
              ? [{ ...scores[0], pp: 999, fcPp: 1001, title: 'Recovered song' }]
              : [],
          issues: [],
        };
      }
      if (command === 'start_downloads') {
        const options = args.options as DownloadOptions;
        if (options.action === 'resume') {
          if (!downloadBatch) throw new Error('There is no saved download batch to resume');
          events.push('download queue resumed');
        } else {
          if (options.action === 'automatic' && downloadBatch && downloadStep < 5) return;
          downloadBatch = {
            songs: options.songs,
            player: options.player,
            playerLabel: options.playerLabel ?? null,
            resumable: true,
            legacy: false,
          };
          downloadStep = 0;
          events.push('download queue started');
        }
        downloadPaused = false;
        report();
        return;
      }
      if (command === 'pause_downloads') {
        downloadPaused = true;
        events.push('download queue paused');
        report();
        return;
      }
      if (
        command === 'load_library' ||
        command === 'scan_library' ||
        command === 'save_player_account' ||
        command === 'remove_player_account_link' ||
        command === 'select_calculator'
      ) {
        if (command === 'save_player_account') {
          const account = args.account as import('../src/lib/model').PlayerAccount;
          manualLinks = [...manualLinks.filter((a) => a.id !== account.id), account];
        }
        if (command === 'remove_player_account_link')
          manualLinks = manualLinks.filter((a) => a.id !== args.id);
        const library = {
          calculator,
          playerAccounts: reusedIdentity
            ? [
                { id: 42, name: 'Current Name', aliases: ['Current Name'] },
                { id: 99, name: 'Old Name', aliases: ['Old Name'] },
              ]
            : [],
          scores,
          warnings: [],
          defaultPlayer: reusedIdentity ? 'Current Name' : 'Sample player',
          engine: 'Synthetic test fixture',
          calculated: 0,
          reused: scores.length,
          unchanged: scores.length,
          newScores: 0,
          sourceUnchanged: true,
          scanMs: 0,
          stableScores: scores.length,
          lazerScores: 0,
          mergedDuplicates: 0,
          nativeLazerScores: 0,
          gameSources: sources,
        };
        if (command === 'scan_library') {
          scanPhase = 'running';
          let steps = new URLSearchParams(location.search).has('slowScan') ? 60 : 1;
          while (steps && String(scanPhase) !== 'cancelling') {
            if (scanPhase === 'running') steps--;
            await new Promise((resolve) => setTimeout(resolve, 100));
          }
          const cancelled = String(scanPhase) === 'cancelling';
          scanPhase = 'idle';
          return { library, completed: cancelled ? 0 : sources.length, errors: [], cancelled };
        }
        return library;
      }
      if (command === 'export_scores_csv') {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(
          new Blob([String(args.csv)], { type: 'text/csv;charset=utf-8' }),
        );
        a.download = 'osu-scores.csv';
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 60000);
        return true;
      }
      if (command === 'save_sources') {
        sources = args.sources as typeof sources;
        events.push(`saved ${sources.length} folders`);
        report();
        return sources;
      }
      if (command === 'audio_track') {
        const behavior = new URLSearchParams(location.search).get('audio');
        if (behavior === 'missing') return null;
        if (behavior === 'hang') return new Promise(() => {});
        return silentAudio;
      }
      if (command === 'replay_availability')
        return {
          available: (args.ids as string[])
            .filter((id) => !onlineFixture || exportedReplays.has(id))
            .map((id) => ({ id, filename: 'sample.osr' })),
          warning: null,
        };
      if (command === 'plugin:dialog|open') {
        events.push('folder prompt');
        report();
        return 'Test exports';
      }
      if (command === 'export_replay') {
        exportedReplays.add(String(args.id));
        if (args.online) events.push('online replay download');
        events.push(`export to ${args.directory}`);
        report();
        return 'Test exports/sample.osr';
      }
      if (command === 'get_replay_launchers') return { ...replayLaunchers };
      if (command === 'choose_replay_launcher') {
        const client = args.client as ReplayClient;
        replayLaunchers[client] = `C:/Test games/${client}/osu!.exe`;
        events.push(`choose ${client} launcher`);
        report();
        return saveReplayLaunchers();
      }
      if (command === 'clear_replay_launcher') {
        const client = args.client as ReplayClient;
        replayLaunchers[client] = null;
        if (replayLaunchers.preferred === client) replayLaunchers.preferred = 'default';
        return saveReplayLaunchers();
      }
      if (command === 'set_replay_preference') {
        replayLaunchers.preferred = args.destination as ReplayDestination;
        return saveReplayLaunchers();
      }
      if (command === 'reveal_replay') {
        events.push(`reveal ${args.path}`);
        report();
        if (new URLSearchParams(location.search).get('replayReveal') === 'failed') {
          throw Error('The replay was saved, but its folder could not be opened.');
        }
        return;
      }
      if (command === 'open_replay') {
        const destination = (args.destination ?? replayLaunchers.preferred) as ReplayDestination;
        events.push(`open ${args.path} with ${destination}`);
        report();
        if (new URLSearchParams(location.search).get('replayOpen') === 'failed') {
          throw Error('Could not open the replay with the system default.');
        }
        if (destination !== 'default' && !replayLaunchers[destination]) {
          throw Error(`Choose an osu!${destination} launcher in Library & settings first.`);
        }
        return;
      }
      throw Error(`Unexpected preview command: ${command}`);
    },
  },
});
report();
await import('../src/main');
