<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { version } from '../package.json';
  import {
    Search,
    SlidersHorizontal,
    LayoutGrid,
    List,
    ArrowUpRight,
    ChevronRight,
    Sun,
    Moon,
    FolderOpen,
    X,
    TrendingUp,
    Settings,
    Disc3,
    Target,
    Star,
    Trophy,
    RefreshCw,
    Database,
    ChevronLeft,
    Check,
    Info,
    Download,
  } from '@lucide/svelte';
  import AppUpdates from './lib/AppUpdates.svelte';
  import RetryList from './lib/RetryList.svelte';
  import { retryScope, readRetryLists, writeRetryLists, pinRetry } from './lib/retry';
  import Attempts from './lib/Attempts.svelte';
  import ComparePlayers from './lib/ComparePlayers.svelte';
  import SavedSearches from './lib/SavedSearches.svelte';
  import { criteria, conflicts, fullHistory } from './lib/exploration';
  import Artwork from './lib/Artwork.svelte';
  import CopyTable from './lib/CopyTable.svelte';
  import TrendChart from './lib/TrendChart.svelte';
  import MusicPlayer, { type Track } from './lib/MusicPlayer.svelte';
  import DownloadPanel from './lib/DownloadPanel.svelte';
  import ReplayActions from './lib/ReplayActions.svelte';
  import ReplaySettings from './lib/ReplaySettings.svelte';
  import { displayReplayPath, openReplay, revealReplay } from './lib/replayActions';
  import {
    defaultFilters,
    playerKey,
    attemptKey,
    gainLabel,
    displaySongName,
    type Drill,
    scoreMods,
    hitBreakdown,
    scoreWebsiteLink,
    type Score,
    type Filters,
    type GameSource,
    clampPage,
  } from './lib/model';
  import { ScoreClient } from './lib/scoreClient';
  import type { LibraryInfo, LibrarySummary } from './lib/scoreStore';
  import AccountLinks from './lib/AccountLinks.svelte';
  import {
    isDesktop,
    loadLibrary,
    scanLibrary,
    scanProgress,
    discardInterruptedImport,
    startupRetryList,
    controlImport,
    controlCalculations,
    prioritizeCalculations,
    type QueueAction,
    type ScanProgress,
    replayAvailability,
    exportReplay,
    connectOnlineReplays,
    disconnectOnlineReplays,
    restoreApiConnection,
    forgetApiConnection,
    openApiRegistration,
    openScorePage,
    type ApiConnection,
    checkOnlineReplay,
    type OnlineReplayStatus,
    saveSources,
    saveCsv,
    audioTrack,
    startDownloads,
    downloadStatus,
    pauseDownloads,
    type DownloadStatus,
    calculationStatus,
    startCalculations,
    selectCalculator,
    type CalculationStatus,
    refreshPlayerIdentity,
  } from './lib/backend';
  import { themes } from './lib/themes';
  import type { QueryResult } from './lib/query';
  import { withTimeout } from './lib/async';
  import { checkReplayPage } from './lib/replayQueue';

  function showDialog(node: HTMLDialogElement) {
    const previous = document.activeElement as HTMLElement | null;
    node.showModal();
    return {
      destroy() {
        node.close();
        previous?.focus();
      },
    };
  }
  function read<T>(key: string, fallback: T): T {
    try {
      return JSON.parse(localStorage.getItem(key) || 'null') ?? fallback;
    } catch {
      return fallback;
    }
  }
  let filters = $state<Filters>({ ...defaultFilters, ...read('sx-filters', {}) });
  let view = $state<'cards' | 'table'>(read('sx-view', 'cards'));
  let section = $state<'explore' | 'trends' | 'settings' | 'retry' | 'compare'>('explore');
  let retryLists = $state(readRetryLists());
  let retryError = $state(false);
  $effect(() => {
    retryError = !writeRetryLists($state.snapshot(retryLists));
  });
  function isPinned(score: Score) {
    const scope = retryScope(playerKey(score), String(score.mode), sample);
    return retryLists[scope]?.pins.some((p) => p.key === attemptKey(score));
  }
  let entireHistory = $state(false);
  let drill = $state.raw<Drill | null>(null);
  let returnPage = 0,
    returnScroll = 0,
    restoreScroll: number | null = null;
  const inAnalysis = $derived(section === 'trends' || !!drill);
  let effective = $derived(inAnalysis && entireHistory ? fullHistory(filters) : filters);
  function openPeriod(period: string) {
    if (searching) return;
    returnPage = page;
    returnScroll = window.scrollY;
    drill = { period, metric, unique };
    page = 0;
    section = 'explore';
  }
  function backToTrends() {
    page = returnPage;
    restoreScroll = returnScroll;
    drill = null;
    section = 'trends';
  }
  let marked = $state<string[]>([]);

  let exportingCsv = $state(false);
  async function exportAll() {
    if (searching || exportingCsv) return;
    exportingCsv = true;
    try {
      const { csv, count } = await client.request(
        'export',
        $state.snapshot(effective),
        drill,
        preferRomanized,
      );
      if (isDesktop) {
        if (await saveCsv(csv)) message = `Saved ${count.toLocaleString()} scores to CSV.`;
      } else {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }));
        a.download = `osu-scores-${new Date().toISOString().slice(0, 10)}.csv`;
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 60000);
        message = `Prepared ${count.toLocaleString()} scores for CSV download.`;
      }
    } catch (reason) {
      error = String(reason);
    } finally {
      exportingCsv = false;
    }
  }
  function markPlayer() {
    if (!sample) localStorage.setItem('sx-player-selected', 'yes');
  }
  let theme = $state(localStorage.getItem('sx-theme') || 'dark');
  let preferRomanized = $state(read<boolean>('sx-romanize-japanese', true) !== false);
  const songTitle = (score: Score) =>
    displaySongName(score.title, score.titleRomanized, preferRomanized);
  const songArtist = (score: Score) =>
    displaySongName(score.artist, score.artistRomanized, preferRomanized);
  const client = new ScoreClient();
  onMount(() => () => client.close());
  let sample = $state(false);
  let library = $state.raw<LibraryInfo | null>(null);
  let catalog = $state.raw<LibrarySummary>({
    count: 0,
    rated: 0,
    allMods: [],
    modChoices: ['NM'],
    players: [],
    names: new Map(),
  });
  let revision = $state(0);
  let busy = $state(false),
    error = $state(''),
    message = $state(''),
    importing = $state(false),
    advanced = $state(false);
  let gameSources = $state<GameSource[]>(
    read(
      'sx-game-sources',
      [
        { kind: 'stable' as const, root: read('sx-root', ''), songs: read('sx-songs', '') || null },
        { kind: 'lazer' as const, root: read('sx-lazer-root', ''), songs: null },
      ].filter((s) => s.root),
    ),
  );
  let draftSources = $state<GameSource[]>([]);
  let folderError = $state('');
  let draftAutomatic = $state(false),
    draftSongs = $state('');
  function editFolders() {
    draftSources = $state.snapshot(gameSources);
    draftSongs = downloadSongs;
    draftAutomatic = automaticDownloads;
    folderError = '';
    importing = true;
  }
  let replayFolder = $state(read<string>('sx-replay-folder', ''));
  let autoRevealReplay = $state(read<boolean>('sx-replay-auto-reveal', false));
  let automaticDownloads = $state(read<boolean>('sx-auto-downloads', false));
  let downloadSongs = $state(read<string>('sx-download-songs', ''));
  let apiClientId = $state(''),
    apiClientSecret = $state('');
  let queue = $state.raw<DownloadStatus | null>(null);
  let calculator = $state('lazer');
  let calculationProgress = $state.raw<CalculationStatus | null>(null);
  let selectingCalculator = $state(false);
  let progress = $state.raw<ScanProgress | null>(null);
  let scanning = $state(false);
  let importEpoch = 0;
  let controlling = $state(false);
  const downloadFolders = $derived([
    ...new Set(
      (importing ? draftSources : gameSources)
        .filter((s) => s.kind === 'stable' && s.root)
        .map((s) => s.songs || `${s.root.replace(/[\\/]+$/, '')}/Songs`),
    ),
  ]);
  $effect(() => {
    localStorage.setItem('sx-auto-downloads', JSON.stringify(automaticDownloads));
    localStorage.setItem('sx-download-songs', JSON.stringify(downloadSongs));
  });
  let replayIds = $state.raw(new Set<string>());
  let replayWarning = $state('');
  let onlineEnabled = $state(read<boolean>('sx-online-replays', true));
  let onlineConnected = $state(false),
    onlineConnecting = $state(false),
    onlineChecking = $state(false);
  let onlineWarning = $state(''),
    onlineEpoch = $state(0);
  let onlineReplays = $state.raw(new Map<string, OnlineReplayStatus>());
  let onlineProgress = $state({ checked: 0, total: 0, available: 0, skipped: 0 });
  const onlineProgressLabel = $derived(
    `Online replays: ${onlineProgress.checked}/${onlineProgress.total} checked · ${onlineProgress.available} available${onlineProgress.skipped ? ` · ${onlineProgress.skipped} could not be verified` : ''}${onlineChecking ? ' · Checking…' : onlineProgress.checked < onlineProgress.total ? ' · Paused' : ''}`,
  );
  let exporting = $state('');
  let exportFeedback = $state<{ id: string; text: string } | null>(null);
  let replayExports = $state.raw(new Map<string, string>());
  let track = $state.raw<Track | null>(null);
  let loadingSong = $state(false),
    songMessage = $state('');
  let songRequest = 0;
  $effect(() => {
    void selected?.id;
    songRequest++;
    loadingSong = false;
    songMessage = '';
  });
  let selected = $state<Score | null>(null),
    page = $state(0);
  let metric = $state<'stars' | 'pp' | 'accuracy'>(read('sx-metric', 'stars')),
    bucket = $state<'year' | 'month'>('year'),
    unique = $state(false);
  const size = 36;
  const presets = [
    { id: 'all', label: 'All scores', icon: Disc3 },
    { id: 'oneMiss', label: '1× miss chokes', icon: Target },
    { id: 'ssChoke', label: 'SS chokes', icon: Star },
    { id: 'fc', label: 'Full combos', icon: Trophy },
    { id: 'ss', label: 'SS scores', icon: Check },
    { id: 'comboChoke', label: 'Combo chokes', icon: Target },
  ];
  let searching = $state(false);
  let requestId = 0;
  let result = $state.raw<QueryResult & { rows: Score[] }>({
    rows: [],
    requestId: 0,
    total: 0,
    ids: [],
    maps: 0,
    fcs: 0,
    years: [],
    points: [],
  });
  async function loadSnapshot(data: ArrayBuffer, relink = false) {
    const before = filters.player;
    const outcome = await client.request(
      'load',
      data,
      relink
        ? {
            player: before,
            lists: $state.snapshot(retryLists),
            searches: localStorage.getItem('sx-searches'),
          }
        : undefined,
    );
    const { linked } = outcome;
    library = outcome.library;
    catalog = outcome.summary;
    revision++;
    if (linked) {
      if (filters.player === before) {
        filters.player = linked.player;
        if (before && !linked.player)
          message = 'Choose a player to continue with the updated account links.';
      }
      retryLists = linked.lists;
      let saved = linked.saved;
      if (linked.searches !== undefined) {
        try {
          localStorage.setItem('sx-searches', linked.searches);
        } catch {
          saved = false;
        }
      }
      error = saved
        ? ''
        : 'Account links updated. Saved searches could not be updated in local storage.';
    }
    return outcome;
  }

  async function applyUpdates(downloaded: Score[], calculated: Score[]) {
    if (sample || (!downloaded.length && !calculated.length)) return;
    const patch = await client.request('patch', downloaded, calculated, calculator);
    if (patch.changed) {
      catalog = { ...catalog, rated: patch.rated };
      revision++;
    }
  }
  onMount(() => {
    if (!isDesktop) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      if (scanning) {
        const current = await scanProgress().catch(() => null);
        if (active && scanning && current) progress = current;
      }
      // Progress calls drain backend updates. Wait until the initial library
      // exists so those updates cannot be consumed and overwritten at startup.
      if (!library || sample || scanning || selectingCalculator) {
        if (active) timer = setTimeout(poll, 700);
        return;
      }
      let delay = 700;
      const epoch = importEpoch;
      try {
        const [status, calculations] = await Promise.all([downloadStatus(), calculationStatus()]);
        if (!active) return;
        if (scanning || sample || epoch !== importEpoch) {
          timer = setTimeout(poll, 350);
          return;
        }
        // The status panels don't need to retain the last two batches of rows.
        queue = { ...status, updates: [] };
        calculationProgress = { ...calculations, updates: [] };
        if (calculations.updates.length >= 1000) delay = 240;
        await applyUpdates(status.updates, calculator === 'lazer' ? calculations.updates : []);
      } catch {
        /* An older preview may not expose a queue yet. */
      }
      if (active) timer = setTimeout(poll, delay);
    }
    void poll();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });
  let visible = $derived(result.rows);
  let markedRows = $state.raw<Score[]>([]);
  let copyScores = $derived(marked.length ? markedRows : visible);
  $effect(() => {
    void revision;
    const ids = [...marked];
    markedRows = [];
    if (!ids.length) return;
    let active = true;
    client
      .request('lookup', ids)
      .then((rows) => {
        if (active) markedRows = rows;
      })
      .catch((reason) => {
        if (active) error = String(reason);
      });
    return () => {
      active = false;
    };
  });
  const selectedId = $derived(selected?.id);
  $effect(() => {
    void revision;
    const id = selectedId;
    if (!id) return;
    let active = true;
    client
      .request('lookup', [id])
      .then(([row]) => {
        if (active) selected = row ?? null;
      })
      .catch((reason) => {
        if (active) error = String(reason);
      });
    return () => {
      active = false;
    };
  });
  let replayPageKey = $derived(
    JSON.stringify([
      ...new Set([
        ...(selected ? [selected.id] : []),
        ...(section === 'explore' ? visible.map((s) => s.id) : []),
      ]),
    ]),
  );
  $effect(() => {
    localStorage.setItem('sx-replay-folder', JSON.stringify(replayFolder));
    localStorage.setItem('sx-replay-auto-reveal', JSON.stringify(autoRevealReplay));
  });
  $effect(() => {
    localStorage.setItem('sx-online-replays', JSON.stringify(onlineEnabled));
  });
  $effect(() => {
    if (!isDesktop || sample || calculator !== 'lazer') return;
    const ids: string[] = JSON.parse(replayPageKey);
    const timer = setTimeout(() => void prioritizeCalculations(ids).catch(() => {}), 80);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const ids: string[] = JSON.parse(replayPageKey);
    const online = onlineEnabled && onlineConnected;
    onlineChecking = false;
    onlineProgress = { checked: 0, total: 0, available: 0, skipped: 0 };
    void onlineEpoch;
    if (!isDesktop || sample || !ids.length) {
      replayIds = new Set();
      return;
    }
    let active = true;
    let retry: ReturnType<typeof setTimeout> | undefined;
    replayIds = new Set();
    replayAvailability(ids)
      .then(async (status) => {
        if (!active) return;
        replayIds = new Set(status.available.map((r) => r.id));
        replayWarning = status.warning || '';
        if (!online) return;
        await new Promise((resolve) => setTimeout(resolve, 300));
        if (!active) return;
        const pending = ids.filter((id) => !status.available.some((r) => r.id === id));
        onlineProgress = { checked: 0, total: pending.length, available: 0, skipped: 0 };
        onlineChecking = true;
        try {
          await checkReplayPage(
            pending,
            checkOnlineReplay,
            () => active,
            (result) => {
              onlineReplays = new Map(onlineReplays).set(result.id, result);
              if (result.state === 'rate-limited') {
                onlineWarning = result.message;
                retry = setTimeout(
                  () => {
                    if (active) onlineEpoch++;
                  },
                  Math.max(1, result.retryAfter || 60) * 1000,
                );
                return;
              }
              onlineProgress = {
                ...onlineProgress,
                checked: onlineProgress.checked + 1,
                available: onlineProgress.available + Number(result.state === 'available'),
                skipped: onlineProgress.skipped + Number(result.state === 'mismatch'),
              };
            },
            (id, e) => {
              const message = String(e);
              onlineReplays = new Map(onlineReplays).set(id, {
                id,
                state: 'error',
                message,
                retryAfter: null,
              });
              onlineProgress = {
                ...onlineProgress,
                checked: onlineProgress.checked + 1,
                skipped: onlineProgress.skipped + 1,
              };
            },
          );
        } finally {
          if (active) onlineChecking = false;
        }
      })
      .catch((e) => {
        if (active) replayWarning = String(e);
      });
    return () => {
      active = false;
      if (retry) clearTimeout(retry);
    };
  });
  $effect(() => {
    void revision;
    const query = {
      requestId: ++requestId,
      filters: $state.snapshot(effective),
      drill,
      page,
      size,
      metric,
      bucket,
      unique,
      progression: section === 'trends',
    };
    if (section !== 'explore' && section !== 'trends') {
      searching = false;
      return;
    }
    searching = true;
    const timer = setTimeout(
      async () => {
        try {
          const response = await client.request('query', query);
          if (query.requestId !== requestId) return;
          result = response;
          if (restoreScroll !== null) {
            const y = restoreScroll;
            restoreScroll = null;
            void tick().then(() => window.scrollTo(0, y));
          }
          if (page > clampPage(page, result.total, size))
            page = clampPage(page, result.total, size);
        } catch (reason) {
          if (query.requestId === requestId) error = String(reason);
        } finally {
          if (query.requestId === requestId) searching = false;
        }
      },
      filters.search ? 120 : 0,
    );
    return () => clearTimeout(timer);
  });
  let players = $derived(catalog.players);
  const checkedAccounts = new Set<number>();
  async function refreshIdentity(id: number, report = false) {
    if (!isDesktop || sample || id <= 1) return;
    checkedAccounts.add(id);
    try {
      const original = library;
      const identity = await refreshPlayerIdentity(id);
      if (sample || library !== original || scanning) return;
      const player = filters.player;
      const updated = await client.request('identity', identity, player);
      if (sample || library !== original) return;
      if (filters.player === player) filters.player = updated.player;
      catalog = { ...catalog, players: updated.players, names: updated.names };
      if (library) library = { ...library, playerAccounts: identity.accounts };
      revision++;
      if (report) message = 'Player names refreshed from osu! profiles.';
    } catch (e) {
      if (report) error = String(e);
    }
  }
  $effect(() => {
    const id = filters.player.startsWith('id:') ? Number(filters.player.slice(3)) : 0;
    if (!busy && id > 1 && !checkedAccounts.has(id)) void refreshIdentity(id);
  });
  let selectedPlayerLabel = $derived(
    players.find((p) => p.value === filters.player)?.label || filters.player,
  );
  $effect(() => {
    if (filters.player && !players.some((p) => p.value === filters.player)) {
      const matching = players.filter((p) =>
        p.names.some((n) => n.toLowerCase() === filters.player.toLowerCase()),
      );
      if (matching.length === 1) filters.player = matching[0].value;
      else if (players.length && !/^(id|name):/.test(filters.player)) {
        filters.player = '';
        message = 'The saved name could not identify one player. Choose a player to continue.';
      }
    }
  });
  let allMods = $derived(catalog.allMods);
  let modChoices = $derived(catalog.modChoices);
  let mods = $derived(
    filters.mod && !modChoices.includes(filters.mod) ? [...modChoices, filters.mod] : modChoices,
  );
  let wantedMods: string[] = $derived(filters.mod.match(/.{1,2}/g) ?? []);
  function toggleMod(m: string) {
    const current = wantedMods.filter((value) => value !== 'NM');
    filters.mod = (
      current.includes(m) ? current.filter((value) => value !== m) : [...current, m]
    ).join('');
  }
  let currentPreset = $derived(presets.find((p) => p.id === filters.preset) || presets[0]);
  let trendPoints = $derived(result.points);
  let rated = $derived(catalog.rated);
  let filteredDates = $derived(result.years);
  let summary = $derived([
    { label: 'Imported scores', value: catalog.count.toLocaleString() },
    {
      label: 'Beatmaps in view',
      value: result.maps.toLocaleString(),
    },
    { label: 'Full combos in view', value: result.fcs.toLocaleString() },
    { label: 'Years in view', value: new Set(filteredDates).size.toLocaleString() },
  ]);
  $effect(() => {
    const data = JSON.stringify(filters);
    if (!sample) localStorage.setItem('sx-filters', data);
    page = 0;
    marked = [];
  });
  $effect(() => {
    void drill;
    marked = [];
  });
  $effect(() => {
    if (!sample) localStorage.setItem('sx-view', JSON.stringify(view));
  });
  $effect(() => {
    if (section !== 'explore') drill = null;
    window.scrollTo(0, 0);
  });
  $effect(() => {
    localStorage.setItem('sx-theme', theme);
    document.documentElement.dataset.theme = theme;
  });
  $effect(() => {
    if (!sample) localStorage.setItem('sx-metric', JSON.stringify(metric));
  });
  onMount(async () => {
    if (isDesktop) {
      busy = true;
      try {
        const [initial, openRetries, previous] = await Promise.all([
          loadLibrary(),
          startupRetryList(),
          scanProgress(),
        ]);
        const { library: loaded } = await loadSnapshot(initial);
        progress = previous;
        calculator = loaded.calculator || 'rosu';
        if (loaded.gameSources) gameSources = loaded.gameSources;
        defaultPlayer();
        const matches = loaded.playerAccounts?.filter((a) =>
          [a.name, ...a.aliases].some(
            (n) => n.toLowerCase() === library?.defaultPlayer?.toLowerCase(),
          ),
        );
        const own = matches?.length === 1 ? matches[0] : undefined;
        if (openRetries) {
          filters.mode = '0';
          if (own) filters.player = `id:${own.id}`;
          else if (loaded.defaultPlayer) filters.player = loaded.defaultPlayer;
          section = 'retry';
        }
        if (openRetries && gameSources.length && progress?.phase === 'idle') {
          // A retry shortcut checks for newly played scores without initiating
          // any optional map downloads or replacing an interrupted import.
          await scan(false, 'both', false, false);
        } else if (calculator === 'lazer') {
          await startCalculations();
        }
        if (own && !checkedAccounts.has(own.id)) void refreshIdentity(own.id);
      } catch (e) {
        error = String(e);
      } finally {
        busy = false;
      }
    }
  });
  const number = (n: number | null, digits = 0) =>
    n === null
      ? '—'
      : n.toLocaleString(undefined, {
          minimumFractionDigits: digits,
          maximumFractionDigits: digits,
        });
  let sampleView: {
    filters: Filters;
    view: 'cards' | 'table';
    metric: typeof metric;
    bucket: typeof bucket;
    unique: boolean;
    advanced: boolean;
    entireHistory: boolean;
  } | null = null;
  function restoreView() {
    if (!sample) return;
    sample = false;
    drill = null;
    if (sampleView)
      ({ filters, view, metric, bucket, unique, advanced, entireHistory } = sampleView);
    sampleView = null;
    message = '';
  }
  async function returnToLibrary() {
    try {
      if (isDesktop) await loadSnapshot(await loadLibrary());
      else {
        catalog = await client.request('sample', false);
        revision++;
      }
      if (library?.gameSources) gameSources = library.gameSources;
      restoreView();
      section = 'explore';
    } catch (e) {
      error = String(e);
    }
  }
  async function demo() {
    if (sample || busy) return;
    let next: LibrarySummary;
    try {
      next = await client.request('sample', true);
    } catch (reason) {
      error = String(reason);
      return;
    }
    drill = null;
    sampleView = {
      filters: $state.snapshot(filters),
      view,
      metric,
      bucket,
      unique,
      advanced,
      entireHistory,
    };
    entireHistory = false;
    catalog = next;
    revision++;
    sample = true;
    filters = { ...defaultFilters, player: 'name:sample player' };
    message = 'Sample library loaded. Values are illustrative; your files have not been imported.';
  }
  function defaultPlayer() {
    if (
      !filters.player &&
      !localStorage.getItem('sx-player-selected') &&
      library?.defaultPlayer &&
      catalog.names.has(library.defaultPlayer.trim().toLowerCase())
    )
      filters.player = library.defaultPlayer;
  }
  async function playSong(score: Score) {
    const request = ++songRequest;
    loadingSong = true;
    songMessage = '';
    try {
      const url = await withTimeout(
        audioTrack(score.id),
        8000,
        'Audio lookup took too long. Try another score or rescan your libraries.',
      );
      if (request !== songRequest) return;
      if (!url) {
        songMessage = 'No installed audio found for this map. Rescan after adding its beatmap.';
        return;
      }
      track = {
        id: score.id,
        url,
        title: score.title,
        artist: score.artist,
        titleRomanized: score.titleRomanized,
        artistRomanized: score.artistRomanized,
      };
      songMessage = '';
      selected = null;
    } catch (e) {
      if (request === songRequest) songMessage = String(e);
    } finally {
      if (request === songRequest) loadingSong = false;
    }
  }
  async function chooseReplayFolder(): Promise<string | null> {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const folder = await open({
      directory: true,
      multiple: false,
      title: 'Choose where to save exported replays',
      ...(replayFolder ? { defaultPath: replayFolder } : {}),
    });
    if (typeof folder !== 'string') return null;
    replayFolder = folder;
    return folder;
  }
  const selectedWebsite = $derived(selected ? scoreWebsiteLink(selected) : null);
  async function visitScore(event: MouseEvent, score: Score) {
    if (!isDesktop) return;
    event.preventDefault();
    const link = scoreWebsiteLink(score);
    if (!link) return;
    try {
      await openScorePage(link);
    } catch (e) {
      exportFeedback = { id: score.id, text: String(e) };
    }
  }
  async function downloadReplay(score: Score, openAfter = false) {
    if (exporting || !isDesktop || sample) return;
    exporting = score.id;
    exportFeedback = null;
    try {
      const folder = replayFolder || (await chooseReplayFolder());
      if (!folder) return;
      const destination = await exportReplay(score.id, folder, !replayIds.has(score.id));
      replayIds = new Set(replayIds).add(score.id);
      const recent = new Map(replayExports);
      recent.delete(score.id);
      recent.set(score.id, destination);
      if (recent.size > 128) {
        const oldest = recent.keys().next();
        if (!oldest.done) recent.delete(oldest.value);
      }
      replayExports = recent;
      const saved = `Replay saved to ${displayReplayPath(destination)}`;
      message = saved;
      exportFeedback = { id: score.id, text: saved };
      error = '';
      // Complete the export before asking the OS to handle it. The file stays
      // available through both actions if the automatic handoff fails.
      try {
        if (openAfter) await openReplay(destination);
        else if (autoRevealReplay) await revealReplay(destination);
      } catch (e) {
        error = String(e);
        exportFeedback = { id: score.id, text: `${saved}. ${error}` };
      }
    } catch (e) {
      error = String(e);
      exportFeedback = { id: score.id, text: error };
    } finally {
      exporting = '';
    }
  }
  let apiSaved = $state(false),
    savedApiClientId = $state('');
  let canReuseApiSecret = $derived(
    apiSaved && !!savedApiClientId && apiClientId.trim() === savedApiClientId,
  );
  function applyApiState(state: ApiConnection) {
    onlineConnected = state.connected;
    apiSaved = state.saved;
    savedApiClientId = state.clientId;
    apiClientId = state.clientId;
    apiClientSecret = '';
    onlineWarning = state.message;
    if (state.connected) onlineEpoch++;
  }
  onMount(() => {
    if (!isDesktop) return;
    onlineConnecting = true;
    void restoreApiConnection()
      .then(applyApiState)
      .catch((e) => (onlineWarning = String(e)))
      .finally(() => (onlineConnecting = false));
  });
  async function showApiSettings() {
    importing = false;
    section = 'settings';
    await tick();
    document
      .getElementById('osu-api-settings')
      ?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    document.getElementById('osu-api-client-id')?.focus({ preventScroll: true });
  }
  async function visitApiRegistration(event: MouseEvent) {
    if (!isDesktop) return;
    event.preventDefault();
    try {
      await openApiRegistration();
    } catch (e) {
      onlineWarning = String(e);
    }
  }
  async function connectReplays() {
    onlineConnecting = true;
    onlineWarning = '';
    try {
      applyApiState(await connectOnlineReplays(apiClientId.trim(), apiClientSecret.trim()));
    } catch (e) {
      onlineWarning = String(e);
    } finally {
      onlineConnecting = false;
    }
  }
  async function disconnectReplays() {
    onlineConnecting = true;
    try {
      applyApiState(await disconnectOnlineReplays());
      onlineChecking = false;
      onlineReplays = new Map();
    } catch (e) {
      onlineWarning = String(e);
    } finally {
      onlineConnecting = false;
    }
  }
  async function forgetApi() {
    onlineConnecting = true;
    try {
      applyApiState(await forgetApiConnection());
      onlineReplays = new Map();
    } catch (e) {
      onlineWarning = String(e);
    } finally {
      onlineConnecting = false;
    }
  }
  async function changeCalculator(value: string) {
    selectingCalculator = true;
    importEpoch++;
    try {
      const outcome = await loadSnapshot(await selectCalculator(value));
      calculator = outcome.library.calculator || value;
    } catch (e) {
      error = String(e);
    } finally {
      selectingCalculator = false;
    }
  }
  async function replaceAccounts(next: ArrayBuffer) {
    await loadSnapshot(next, true);
  }
  async function chooseDownloadSongs() {
    if (!isDesktop) return;
    const { open } = await import('@tauri-apps/plugin-dialog');
    const folder = await open({
      directory: true,
      multiple: false,
      title: 'Choose a stable Songs folder for downloaded beatmaps',
    });
    if (typeof folder === 'string') {
      if (importing) draftSongs = folder;
      else downloadSongs = folder;
    }
  }
  async function beginDownloads(action: 'new' | 'resume' | 'automatic' = 'new') {
    try {
      const songs = importing ? draftSongs : downloadSongs;
      if (action !== 'resume' && !songs.trim()) {
        error = 'Choose a Songs folder for downloaded beatmaps first.';
        editFolders();
        return;
      }
      await startDownloads(
        action === 'resume'
          ? { action }
          : {
              action,
              songs,
              player: filters.player || null,
              playerLabel: selectedPlayerLabel,
            },
      );
      queue = {
        running: true,
        phase: 'preparing',
        message: 'Preparing missing beatmap downloads…',
        total: 0,
        completed: 0,
        unavailable: 0,
        pending: 0,
        bytes: 0,
        totalBytes: null,
        installedSets: 0,
        updates: [],
        issues: [],
      };
      if (importing && action !== 'resume') downloadSongs = songs;
      importing = false;
      error = '';
    } catch (e) {
      if (importing) folderError = String(e);
      else error = String(e);
    }
  }
  async function pauseQueue() {
    try {
      await pauseDownloads();
    } catch (e) {
      error = String(e);
    }
  }
  function addSource(kind: 'stable' | 'lazer') {
    if (!importing) editFolders();
    draftSources.push({ kind, root: '', songs: null });
  }
  $effect(() => {
    localStorage.setItem('sx-game-sources', JSON.stringify(gameSources));
  });
  async function persistSources() {
    if (!isDesktop) return;
    const draft = $state.snapshot(draftSources);
    if (draft.some((s) => !s.root.trim()))
      throw new Error('Choose a game folder for every entry or remove the empty rows.');
    gameSources = await saveSources(draft);
    downloadSongs = draftSongs;
    automaticDownloads = draftAutomatic;
  }
  async function saveFolders(thenScan = false) {
    busy = true;
    folderError = '';
    try {
      await persistSources();
      importing = false;
      error = '';
      if (thenScan) await scan();
      else
        message =
          'Game folders saved. Previously imported scores are kept when a folder is removed.';
    } catch (e) {
      folderError = String(e);
    } finally {
      busy = false;
    }
  }
  async function choose(index: number, which: 'root' | 'songs') {
    if (!isDesktop) return;
    const { open } = await import('@tauri-apps/plugin-dialog');
    const path = await open({
      directory: true,
      multiple: false,
      title:
        which === 'songs'
          ? 'Choose the Songs folder for this install'
          : `Choose your ${draftSources[index].kind} folder`,
    });
    if (typeof path === 'string') {
      draftSources[index][which] = path;
    }
  }
  async function control(queueName: 'import' | 'calculations', action: QueueAction) {
    controlling = true;
    try {
      if (queueName === 'import') {
        if (action === 'cancel' && progress?.phase === 'interrupted')
          await discardInterruptedImport();
        else await controlImport(action);
        progress = await scanProgress();
      } else {
        await controlCalculations(action);
      }
    } catch (e) {
      error = String(e);
    } finally {
      controlling = false;
    }
  }
  async function scan(
    force = false,
    target: 'both' | 'stable' | 'lazer' | number = 'both',
    resume = false,
    allowDownloads = true,
  ) {
    if (queue?.running) {
      error = 'Pause beatmap downloads before starting another import.';
      return;
    }
    busy = true;
    importEpoch++;
    scanning = true;
    error = message = '';
    importing = false;
    let completed = 0;
    let cancelled = false;
    try {
      const selectedSources = $state
        .snapshot(gameSources)
        .filter((s, i) => target === 'both' || s.kind === target || i === target);
      if (!resume && !selectedSources.length)
        throw new Error('No matching game folders configured.');
      const outcome = await loadSnapshot(await scanLibrary(resume ? null : selectedSources, force));
      const latest = outcome.library;
      completed = outcome.completed;
      cancelled = outcome.cancelled;
      restoreView();
      defaultPlayer();
      error = outcome.errors.join(' ');
      message = `${cancelled ? 'Import cancelled' : completed ? 'Library ready' : 'No folders imported'} · ${completed} folders checked · ${(latest.newScores ?? 0).toLocaleString()} new scores · ${catalog.count.toLocaleString()} combined scores · ${latest.calculated.toLocaleString()} calculations saved`;
    } catch (e) {
      error = String(e);
    } finally {
      scanning = false;
      progress = await scanProgress().catch(() => null);
      busy = false;
    }
    if (completed && !cancelled && automaticDownloads && allowDownloads) {
      await tick();
      if (!queue?.batch?.resumable) await beginDownloads('automatic');
    }
  }
  function preset(id: string) {
    drill = null;
    filters.preset = id;
    section = 'explore';
  }
  function goPage(target: number) {
    page = clampPage(target, result.total, size);
  }
</script>

{#snippet filterSummary()}
  {@const active = criteria(filters, currentPreset.label)}
  {#if active.length}<div class="filter-chips" aria-label="Active filters">
      {#each active as item (item)}<button
          class="button small"
          aria-label={'Remove ' + item.label}
          onclick={() => Object.assign(filters, item.patch)}>{item.label} <X size={12} /></button
        >{/each}
    </div>{/if}
  {#each conflicts(filters) as item (item)}
    <div class="notice" role="alert">
      <Info size={16} /><span>{item.reason}</span><button
        class="button small"
        onclick={() => Object.assign(filters, item.patch)}>{item.label}</button
      >
    </div>
  {/each}
{/snippet}

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && !busy) {
      selected = null;
      importing = false;
    }
  }}
/>
<div class="app-shell">
  <aside class="sidebar">
    <a class="brand" href="#explore" onclick={() => preset('all')}
      ><div class="brand-mark"><span></span></div>
      <div>score explorer<small>YOUR PLAYS, REDISCOVERED</small></div></a
    >
    <div class="nav-caption">LIBRARY</div>
    <button class:active={section === 'explore'} class="nav-item" onclick={() => preset('all')}
      ><Disc3 size={18} />Explore scores<span class="nav-count"
        >{catalog.count ? number(catalog.count) : '—'}</span
      ></button
    >
    <button
      class:active={section === 'trends'}
      class="nav-item"
      onclick={() => (section = 'trends')}><TrendingUp size={18} />Progression</button
    >
    <button class:active={section === 'retry'} class="nav-item" onclick={() => (section = 'retry')}
      ><Target size={18} />Retry list</button
    >
    <button
      class:active={section === 'compare'}
      class="nav-item"
      onclick={() => (section = 'compare')}><Trophy size={18} />Compare players</button
    >
    <div class="nav-caption discoveries">DISCOVER</div>
    {#each presets.slice(1) as p (p.id)}<button
        class="nav-item secondary"
        class:selected-preset={section === 'explore' && filters.preset === p.id}
        onclick={() => preset(p.id)}><p.icon size={16} />{p.label}</button
      >{/each}
    <div class="sidebar-spacer"></div>
    <MusicPlayer {track} {preferRomanized} />
    <div class="local-note">
      <span class="status-dot"></span>{sample
        ? 'Sample library'
        : catalog.count
          ? 'Local library ready'
          : 'Your library, on your device'}<small
        >{sample ? 'Illustrative scores only' : 'No uploads. Original files stay untouched.'}</small
      >
    </div>
    <button
      class="nav-item"
      class:active={section === 'settings'}
      onclick={() => (section = 'settings')}><Settings size={17} />Library & settings</button
    >
    <div class="sidebar-footer">
      <span>EARLY BUILD <b>{version}</b></span><button
        class="icon-button"
        aria-label="Toggle light or dark theme"
        onclick={() => (theme = theme === 'dark' ? 'light' : 'dark')}
        >{#if theme === 'dark'}<Sun size={17} />{:else}<Moon size={17} />{/if}</button
      >
    </div>
  </aside>

  <main>
    <header class="topbar">
      <span class="breadcrumb"
        >Your library <ChevronRight size={14} /><strong
          >{section === 'explore'
            ? 'Explore scores'
            : section === 'trends'
              ? 'Progression'
              : section === 'retry'
                ? 'Retry list'
                : section === 'compare'
                  ? 'Compare players'
                  : 'Settings'}</strong
        ></span
      >
      <div class="topbar-actions">
        {#if sample}<button class="text-button" onclick={returnToLibrary}>Exit sample</button><span
            class="sample-badge">SAMPLE DATA</span
          >{/if}<span class="local-label"><span class="status-dot"></span> LOCAL FIRST</span><button
          class="button primary small"
          disabled={busy}
          onclick={editFolders}
          ><FolderOpen size={15} />{busy ? 'Importing…' : 'Import scores'}</button
        >
      </div>
    </header>
    <div class="content">
      {#if section === 'settings'}
        <div class="page-heading">
          <div>
            <div class="eyebrow">MAKE YOURSELF AT HOME</div>
            <h1>Library & settings<span class="pink-dot">.</span></h1>
            <p>Local data, remembered preferences, and transparent calculations.</p>
          </div>
        </div>
      {/if}
      {#if isDesktop}
        <AppUpdates
          settings={section === 'settings'}
          configure={() => {
            section = 'settings';
            window.scrollTo(0, 0);
          }}
        />
      {/if}
      {#if retryError}<p role="alert">
          Retry changes could not be saved. Check local storage before closing the app.
        </p>{/if}
      {#if error}<div class="notice error" role="alert">
          <Info size={16} /><span>{error}</span><button
            class="icon-button"
            aria-label="Dismiss error"
            onclick={() => (error = '')}><X size={14} /></button
          >
        </div>{/if}
      {#if message}<div class="notice" role="status">
          <Info size={16} /><span>{message}</span><button
            class="icon-button"
            aria-label="Dismiss notification"
            onclick={() => (message = '')}><X size={14} /></button
          >
        </div>{/if}
      {#if queue?.running}<div class="notice download-notice" role="status">
          <Download size={16} /><span>{queue.message}</span><button
            class="button small"
            onclick={pauseQueue}>Pause downloads</button
          >
        </div>{/if}
      {#if scanning}
        <div class="notice work-progress" role="status">
          <RefreshCw size={16} />
          <span>
            {#if progress && progress.phase !== 'idle' && progress.phase !== 'interrupted'}
              {progress.phase === 'paused'
                ? 'Paused · '
                : progress.phase === 'cancelling'
                  ? 'Cancelling · '
                  : ''}
              Folder {Math.max(1, progress.folder)} of {progress.folders} · {progress.stage ||
                'Starting'}
              {#if progress.total}
                · {number(progress.processed)} / {number(progress.total)}{/if}
            {:else}
              Preparing library…
            {/if}
          </span>
          {#if progress?.phase === 'running' || progress?.phase === 'paused'}
            <button
              class="button small"
              disabled={controlling}
              onclick={() => control('import', progress?.phase === 'paused' ? 'resume' : 'pause')}
              >{progress.phase === 'paused' ? 'Resume' : 'Pause'} import</button
            >
            <button
              class="button small"
              disabled={controlling}
              onclick={() => control('import', 'cancel')}>Cancel import</button
            >
          {/if}
        </div>
      {:else if progress?.phase === 'interrupted'}
        <div class="notice work-progress" role="status">
          <Info size={16} /><span
            >Import interrupted · {progress.folders} folders remaining. Saved calculations will be reused.</span
          >
          <button
            class="button small"
            disabled={busy || sample}
            onclick={() => scan(false, 'both', true)}>Resume import</button
          >
          <button
            class="text-button"
            disabled={busy || controlling}
            onclick={() => control('import', 'cancel')}>Discard pending import</button
          >
        </div>
      {/if}
      {#if calculationProgress && calculator === 'lazer' && !sample && !scanning && (calculationProgress.running || ['paused', 'cancelled', 'failed'].includes(calculationProgress.phase))}
        {@const phase = calculationProgress.phase}
        <div class="notice work-progress" role="status">
          <RefreshCw size={16} />
          <span>
            {#if phase === 'running'}
              Updating lazer PP · {number(calculationProgress.processed)} / {number(
                calculationProgress.total,
              )} scores · {calculationProgress.workers} workers
            {:else}
              {calculationProgress.message || 'Preparing lazer calculations…'}
            {/if}
          </span>
          {#if phase === 'running' || phase === 'preparing' || phase === 'paused'}
            <button
              class="button small"
              disabled={controlling}
              onclick={() => control('calculations', phase === 'paused' ? 'resume' : 'pause')}
              >{phase === 'paused' ? 'Resume' : 'Pause'} calculations</button
            >
            <button
              class="button small"
              disabled={controlling}
              onclick={() => control('calculations', 'cancel')}>Cancel calculations</button
            >
          {:else if phase === 'cancelled' || phase === 'failed'}
            <button
              class="button small"
              disabled={controlling}
              onclick={() => control('calculations', 'resume')}>Restart calculations</button
            >
          {/if}
        </div>
      {/if}
      {#if section === 'retry' || section === 'compare'}
        <div class="page-heading">
          <div>
            <div class="eyebrow">{section === 'retry' ? 'PRACTICE' : 'SHARED MAPS'}</div>
            <h1>
              {section === 'retry' ? 'Retry list' : 'Compare players'}<span class="pink-dot">.</span
              >
            </h1>
            <p>
              {section === 'retry'
                ? 'Choose a goal from your recent form or pin a favorite from score details.'
                : 'Compare the best plays in two imported histories.'} Uses the full library for this
              mode.
            </p>
          </div>
        </div>
        <div class="analysis-controls">
          {#if section === 'retry'}
            <label
              >Player<select bind:value={filters.player} onchange={markPlayer}>
                <option value="">Choose one player</option>{#each players as p (p.value)}<option
                    value={p.value}>{p.label}</option
                  >{/each}
              </select></label
            >
          {/if}
          <label
            >Gamemode<select bind:value={filters.mode}>
              <option value="">{section === 'compare' ? 'All modes' : 'Choose one mode'}</option
              ><option value="0">osu!standard</option><option value="1">osu!taiko</option><option
                value="2">osu!catch</option
              ><option value="3">osu!mania</option>
            </select></label
          >
        </div>
        {#if section === 'retry'}
          <RetryList
            {client}
            {revision}
            player={filters.player}
            mode={filters.mode}
            {sample}
            {preferRomanized}
            bind:lists={retryLists}
            onOpen={(score) => (selected = score)}
          />
        {:else}
          <ComparePlayers
            {client}
            {revision}
            {players}
            player={filters.player}
            mode={filters.mode}
            {preferRomanized}
            onOpen={(score) => (selected = score)}
          />
        {/if}
      {:else if section === 'explore'}
        <div class="page-heading">
          <div>
            <div class="eyebrow">EVERY PLAY HAS A STORY</div>
            <h1>Explore your scores<span class="pink-dot">.</span></h1>
            <p>The records. The almosts. The ones worth another try.</p>
          </div>
          <div class="heading-decoration"><Disc3 size={48} strokeWidth={1} /></div>
        </div>
        <div class="summary-grid">
          {#each summary as item, i (item.label)}<div class="summary">
              <span>{item.label}</span><strong>{item.value}</strong><span class="summary-symbol"
                >{['◉', '◇', '✧', '↗'][i]}</span
              >
            </div>{/each}
        </div>
        {#if drill}
          <div class="notice">
            <button class="button small" onclick={backToTrends}
              ><ChevronLeft size={14} />Back to progression</button
            >
            <span
              >{drill.period} UTC · {drill.metric} · {drill.unique
                ? 'Best per map and mods'
                : 'All contributing plays'} · {selectedPlayerLabel}</span
            >
            <button
              class="text-button"
              onclick={() => (view = view === 'cards' ? 'table' : 'cards')}
              >{view === 'cards' ? 'Table view' : 'Card view'}</button
            >
          </div>
        {:else}
          <div class="preset-strip">
            {#each presets as p (p.id)}<button
                class:chosen={filters.preset === p.id}
                onclick={() => (filters.preset = p.id)}
                ><p.icon size={15} />{p.label}{#if p.id === 'all'}<span
                    >{number(catalog.count)}</span
                  >{/if}</button
              >{/each}
          </div>
          <div class="search-options">
            <fieldset class="source-toggles">
              <legend>Score sources</legend><label
                ><input type="checkbox" bind:checked={filters.includeStable} />stable</label
              ><label><input type="checkbox" bind:checked={filters.includeLazer} />lazer</label>
            </fieldset>
            <SavedSearches bind:filters {sample} onLoad={markPlayer} />
          </div>
          <div class="filter-bar">
            <label class="search-field"
              ><Search size={18} /><input
                aria-label="Search scores"
                placeholder="Search songs, artists, difficulties, mappers…"
                bind:value={filters.search}
              />{#if filters.search}<button
                  class="icon-button"
                  aria-label="Clear search"
                  onclick={() => (filters.search = '')}><X size={14} /></button
                >{/if}</label
            ><select
              class="player-filter"
              aria-label="Player"
              bind:value={filters.player}
              onchange={markPlayer}
              ><option value="">All players</option>{#each players as player (player.value)}<option
                  value={player.value}>{player.label}</option
                >{/each}</select
            ><select class="mode-filter" aria-label="Gamemode" bind:value={filters.mode}
              ><option value="0">osu!standard</option><option value="1">osu!taiko</option><option
                value="2">osu!catch</option
              ><option value="3">osu!mania</option><option value="">All modes</option></select
            ><button class="button" class:enabled={advanced} onclick={() => (advanced = !advanced)}
              ><SlidersHorizontal size={16} />Filters</button
            ><label class="sort-field"
              ><span>Sort by</span><select aria-label="Sort scores" bind:value={filters.sort}
                ><option value="pp">{filters.ascending ? 'Lowest PP' : 'Highest PP'}</option><option
                  value="stars">{filters.ascending ? 'Lowest stars' : 'Highest stars'}</option
                ><option value="fcPp">PP if FC</option><option value="gain">FC PP gain</option
                ><option value="accuracy">Accuracy</option><option value="date"
                  >{filters.ascending ? 'Oldest first' : 'Most recent'}</option
                ></select
              ></label
            >
            <button
              class="button"
              aria-label={filters.ascending ? 'Sort descending' : 'Sort ascending'}
              title={filters.ascending ? 'Sort descending' : 'Sort ascending'}
              onclick={() => (filters.ascending = !filters.ascending)}
              >{filters.ascending ? '↑' : '↓'}</button
            >
            <div class="view-switch">
              <button
                class:chosen={view === 'cards'}
                aria-label="Card view"
                onclick={() => (view = 'cards')}><LayoutGrid size={17} /></button
              ><button
                class:chosen={view === 'table'}
                aria-label="Table view"
                onclick={() => (view = 'table')}><List size={18} /></button
              >
            </div>
          </div>
          {#if advanced}<div class="advanced-filters">
              <label
                title="Show 1 through N non-perfect judgments: 100s, 50s and misses in standard. Excludes SSs; FCs with non-300s remain visible."
                >Max non-300s<input
                  id="non300"
                  type="number"
                  min="1"
                  step="1"
                  placeholder="Any"
                  value={filters.maxNon300 ?? ''}
                  oninput={(e) =>
                    (filters.maxNon300 =
                      e.currentTarget.value === ''
                        ? null
                        : Math.max(0, Math.floor(Number(e.currentTarget.value))))}
                /></label
              >
              <label
                >Minimum stars<input
                  type="number"
                  min="0"
                  step="0.1"
                  bind:value={filters.minStars}
                /></label
              ><label
                >Maximum stars<input
                  type="number"
                  min="0"
                  step="0.1"
                  placeholder="Any"
                  value={filters.maxStars ?? ''}
                  oninput={(e) =>
                    (filters.maxStars =
                      e.currentTarget.value === ''
                        ? null
                        : Math.max(0, Number(e.currentTarget.value)))}
                /></label
              ><label title="Show scores with 1 through N misses. Zero-miss plays are excluded."
                >Maximum misses<input
                  type="number"
                  min="1"
                  step="1"
                  placeholder="Any"
                  value={filters.maxMisses ?? ''}
                  oninput={(e) =>
                    (filters.maxMisses =
                      e.currentTarget.value === ''
                        ? null
                        : Math.max(0, Math.floor(Number(e.currentTarget.value))))}
                /></label
              ><label
                >Mods<select aria-label="Mods" bind:value={filters.mod}
                  ><option value="">Any combination</option>{#each mods as m (m)}<option>{m}</option
                    >{/each}</select
                ></label
              ><label
                >Mod matching<select aria-label="Mod matching" bind:value={filters.modMatch}
                  ><option value="exact">Exact</option><option value="contains">Contains all</option
                  ><option value="exclude">Exclude any</option></select
                ></label
              >
              {#if filters.modMatch !== 'exact' && allMods.length}
                <details class="mod-picker">
                  <summary>Choose multiple mods</summary>
                  <div>
                    {#each allMods as m (m)}<button
                        type="button"
                        class="button small"
                        aria-pressed={wantedMods.includes(m)}
                        onclick={() => toggleMod(m)}>{m}</button
                      >{/each}
                  </div>
                </details>
              {/if}
              <label
                >Without<select
                  value=""
                  onchange={(e) => {
                    const m = e.currentTarget.value;
                    if (m && !filters.excludedMods.includes(m))
                      filters.excludedMods = [...filters.excludedMods, m];
                    e.currentTarget.value = '';
                  }}
                >
                  <option value="">Exclude a mod…</option>{#each allMods as m (m)}<option
                      disabled={filters.excludedMods.includes(m)}>{m}</option
                    >{/each}
                </select></label
              >
              <label
                >Minimum PP<input
                  type="number"
                  min="0"
                  step="any"
                  placeholder="Any"
                  bind:value={filters.minPp}
                /></label
              >
              <label
                >Maximum PP<input
                  type="number"
                  min="0"
                  step="any"
                  placeholder="Any"
                  bind:value={filters.maxPp}
                /></label
              >
              <label
                >Min accuracy %<input
                  type="number"
                  min="0"
                  max="100"
                  step="any"
                  placeholder="Any"
                  bind:value={filters.minAccuracy}
                /></label
              >
              <label
                >Max accuracy %<input
                  type="number"
                  min="0"
                  max="100"
                  step="any"
                  placeholder="Any"
                  bind:value={filters.maxAccuracy}
                /></label
              >
              <label>From (UTC)<input type="date" bind:value={filters.from} /></label>
              <label>Through (UTC)<input type="date" bind:value={filters.to} /></label>
              <label
                >Earlier chokes<select bind:value={filters.hideCleared}>
                  <option value="">Keep all attempts</option><option value="same"
                    >Hide after FC · same mods</option
                  ><option value="any">Hide after FC · any mods</option>
                </select></label
              >
              <label
                class="check-field"
                title="Highest value for the sort metric per player, mode and map revision, across mods. Date uses the latest play."
                ><input type="checkbox" bind:checked={filters.bestPerMap} />Best per map</label
              >
              <button class="text-button" onclick={() => (filters = fullHistory(filters))}
                >Clear filters</button
              >
            </div>{/if}
          {@render filterSummary()}
          {#if filters.preset === 'comboChoke'}<div class="insight-note">
              <Info size={17} />
              <p>
                <strong>Combo choke:</strong> no recorded misses, but the achieved combo is below the
                map's maximum. In standard this can happen after a slider break. This identifies the result,
                not the exact location or cause of the break.
              </p>
            </div>{:else if filters.preset === 'ssChoke'}<div class="insight-note">
              <Info size={17} />
              <p>
                SS chokes have 1–{filters.maxNon300 ?? 1} non-perfect judgments and are not SS plays.
                Change
                <strong>Max non-300s</strong> to include more: for standard, each 100, 50, or miss counts
                as one.
              </p>
            </div>{/if}
        {/if}
        <div class="results-header">
          <span
            ><strong>{number(result.total)}</strong>
            {drill ? 'contributing plays' : currentPreset.label.toLowerCase()}{#if searching}
              · Updating results…{/if}{#if effective.search}
              matching “{filters.search}”{/if}</span
          ><span
            >{#if catalog.count}{filteredDates[0] ?? '—'} — {filteredDates.at(-1) ?? '—'}<span
                class="divider">/</span
              >{sample
                ? 'Sample values'
                : `${rated.toLocaleString()} with calculated stars`}{:else}A little history. A lot
              to discover.{/if}</span
          >
        </div>
        {#if onlineEnabled && onlineConnected && onlineProgress.total > 0}<p
            class="online-replay-progress muted"
            role="status"
          >
            {onlineProgressLabel}
          </p>{/if}
        {#if busy && !catalog.count}<div class="empty-state">
            <RefreshCw class="spin" size={30} />
            <h2>Building your local library</h2>
            <p>
              The first import reads your maps and calculates PP.<br />Next time, saved results will
              load directly.
            </p>
          </div>
        {:else if !catalog.count}<div class="empty-state">
            <div class="empty-orbit"><Disc3 size={40} strokeWidth={1.3} /></div>
            <span class="eyebrow">WELCOME TO YOUR SCORE ARCHIVE</span>
            <h2>Your next discovery is already in your history.</h2>
            <p>
              Connect your osu! libraries to explore your records,<br />one-miss chokes, full
              combos, and everything in between.
            </p>
            <div class="empty-actions">
              <button class="button primary" onclick={editFolders}
                ><FolderOpen size={17} />Connect your library</button
              ><button class="button" onclick={demo}
                >Explore a sample library<ArrowUpRight size={16} /></button
              >
            </div>
            <small
              >{isDesktop
                ? 'Reads scores.db and osu!.db. Never changes your game files.'
                : 'Browser preview · native imports are available in the desktop app.'}</small
            >
          </div>
        {:else if !result.total && searching}<div class="empty-state">
            <RefreshCw class="spin" size={24} />
            <p>Finding your scores…</p>
          </div>
        {:else if !result.total}<div class="empty-state">
            <Search size={30} />
            <h2>No plays match these filters.</h2>
            {#if drill}<button class="button" onclick={backToTrends}>Return to chart</button>
            {:else if !conflicts(filters).length}<p>Try a wider date range or fewer filters.</p>
              <button class="button" onclick={() => (filters = fullHistory(filters))}
                >Clear filters for this player and mode</button
              >
            {/if}
          </div>
        {:else if view === 'cards'}<div class="score-grid">
            {#each visible as score, i (score.id)}{@const hits = hitBreakdown(score)}
              {@const replayExport = replayExports.get(score.id)}
              <article class="score-card">
                <button class="card-open" onclick={() => (selected = score)}
                  ><div class="card-art">
                    <Artwork
                      id={score.id}
                      available={score.hasArtwork}
                      hue={210 + ((i * 37) % 130)}
                    />
                    <div class="card-shade"></div>
                    <div class="card-top">
                      <span class="stars"
                        ><Star size={11} fill="currentColor" />{number(score.stars, 2)}</span
                      ><span class="mod-badge">{scoreMods(score)}</span>
                    </div>
                    <div class="card-map">
                      <span>{songArtist(score) || 'Unknown artist'}</span>
                      <h3>{songTitle(score)}</h3>
                      <p>{score.difficulty}</p>
                    </div>
                  </div>
                  <div class="card-body">
                    <div class="card-primary">
                      <span class="grade" class:fc={score.fc}
                        >{score.ss
                          ? 'SS'
                          : score.fc
                            ? 'FC'
                            : score.misses
                              ? `${score.misses}×`
                              : '—'}</span
                      >
                      <div class="card-pp">{number(score.pp)}<small>pp</small></div>
                      <div class="card-accuracy">
                        {number(score.accuracy, 2)}<small>% accuracy</small>
                      </div>
                    </div>
                    <div class="card-hit-row">
                      <span class="card-hits" title={hits.label} aria-label={hits.label}
                        >{hits.text}</span
                      >
                      {#if !score.fc && score.fcPp !== null}<span
                          class="fc-estimate"
                          title="Estimated PP difference for this play only"
                          >{number(score.fcPp)} pp if FC ({gainLabel(score)})</span
                        >{/if}
                    </div>
                    <div class="card-secondary">
                      <span
                        >{score.misses === 0
                          ? 'No misses'
                          : `${score.misses} miss${score.misses === 1 ? '' : 'es'}`}<span
                          class="middot">·</span
                        >{number(score.combo)} / {number(score.maxCombo)}× combo</span
                      ><time datetime={score.date}>{score.date.slice(0, 10)} UTC</time>
                    </div>
                  </div></button
                >
                <div class="card-footer">
                  <span
                    >{(score.sources?.length ? score.sources : [score.source]).join(' + ')}<span
                      class="middot">·</span
                    >{score.player}</span
                  >{#if replayIds.has(score.id) || (onlineEnabled && onlineConnected && onlineReplays.get(score.id)?.state === 'available')}<button
                      class="replay-button"
                      disabled={!!exporting}
                      title={replayIds.has(score.id)
                        ? 'Export local replay (.osr)'
                        : 'Download online replay (.osr)'}
                      aria-label={`Export replay for ${songTitle(score)}`}
                      onclick={() => downloadReplay(score)}
                      ><Download size={13} />{exporting === score.id
                        ? 'Saving…'
                        : replayIds.has(score.id)
                          ? 'Replay'
                          : 'Online replay'}</button
                    >{:else}<ArrowUpRight size={14} />{/if}
                </div>
                {#if replayExport && !sample}
                  <div class="card-body">
                    <ReplayActions path={replayExport} desktop={isDesktop} />
                  </div>
                {/if}
              </article>{/each}
          </div>
        {:else}
          <div class="search-options">
            <div class="setting-actions">
              <button class="button small" onclick={exportAll} disabled={searching || exportingCsv}
                ><Download size={14} />{exportingCsv
                  ? 'Preparing CSV…'
                  : `Export all ${number(result.total)} to CSV`}</button
              >
              {#if marked.length}<button class="text-button" onclick={() => (marked = [])}
                  >Clear {marked.length} selected</button
                >{/if}
            </div>
            <span class="muted"
              >{marked.length
                ? `Copy ${marked.length} selected rows`
                : 'Copy this page or select rows'} · FC gain is estimated per play</span
            >
          </div>
          <CopyTable
            title={`Scores · ${selectedPlayerLabel || 'All players'} · ${marked.length ? marked.length + ' selected' : 'Page ' + (page + 1)}`}
            disabled={searching || (marked.length > 0 && !markedRows.length)}
            columns={[
              { label: 'Beatmap', maxWidth: 60 },
              { label: 'Player', maxWidth: 26 },
              { label: 'Source' },
              { label: 'Mods', maxWidth: 24 },
              { label: 'Stars', right: true },
              { label: 'Accuracy', right: true },
              { label: 'Misses', right: true },
              { label: 'Combo', right: true },
              { label: 'PP', right: true },
              { label: 'PP if FC', right: true },
              { label: 'Est. gain/play', right: true },
              { label: 'Date UTC' },
            ]}
            rows={copyScores.map((s) => [
              `${songArtist(s)} — ${songTitle(s)} [${s.difficulty}]${s.fc ? ' · FC' : ''}`,
              s.player,
              (s.sources?.length ? s.sources : [s.source]).join('+'),
              scoreMods(s),
              number(s.stars, 2),
              `${number(s.accuracy, 2)}%`,
              String(s.misses),
              `${number(s.combo)}×`,
              number(s.pp, 1),
              number(s.fcPp, 1),
              gainLabel(s),
              s.date.slice(0, 10),
            ])}
          />
          <div class="table-wrap">
            <table>
              <thead
                ><tr
                  ><th>Pick</th><th>Beatmap</th><th>Player · source</th><th>Mods</th><th>Stars</th
                  ><th>Accuracy</th><th>Misses</th><th>Combo</th><th>PP</th><th>PP if FC</th><th
                    >Est. gain/play</th
                  ><th>Date UTC</th></tr
                ></thead
              ><tbody
                >{#each visible as score (score.id)}<tr
                    ><td
                      ><input
                        type="checkbox"
                        checked={marked.includes(score.id)}
                        disabled={searching}
                        onchange={(e) =>
                          (marked = e.currentTarget.checked
                            ? [...marked, score.id]
                            : marked.filter((id) => id !== score.id))}
                        value={score.id}
                        aria-label={`Select ${songTitle(score)} by ${score.player} on ${score.date}`}
                      /></td
                    ><td
                      ><button class="table-map" onclick={() => (selected = score)}
                        ><strong>{songArtist(score)} — {songTitle(score)}</strong><span
                          >{score.difficulty}{score.fc ? ' · FC' : ''}</span
                        ></button
                      ></td
                    ><td
                      >{score.player} · {(score.sources?.length
                        ? score.sources
                        : [score.source]
                      ).join('+')}</td
                    ><td><span class="mod-badge">{scoreMods(score)}</span></td><td
                      >{number(score.stars, 2)}</td
                    ><td>{number(score.accuracy, 2)}%</td><td>{score.misses}</td><td
                      >{number(score.combo)}×</td
                    ><td class="numeric-accent">{number(score.pp, 1)}</td><td
                      >{number(score.fcPp, 1)}</td
                    ><td>{gainLabel(score)}</td><td>{score.date.slice(0, 10)}</td></tr
                  >{/each}</tbody
              >
            </table>
          </div>{/if}
        {#if result.total > size}<div class="pagination">
            <span
              >Showing {page * size + 1}–{Math.min((page + 1) * size, result.total)} of {number(
                result.total,
              )}</span
            >
            <div>
              <button
                class="button small"
                disabled={searching || page === 0}
                onclick={() => goPage(0)}>First</button
              >
              <button
                class="button small"
                aria-label="Back 10 pages"
                disabled={searching || page === 0}
                onclick={() => goPage(page - 10)}>−10</button
              >
              <button
                class="button small"
                disabled={searching || page === 0}
                onclick={() => goPage(page - 1)}><ChevronLeft size={15} />Previous</button
              ><span>{page + 1} / {Math.ceil(result.total / size)}</span><button
                class="button small"
                disabled={searching || (page + 1) * size >= result.total}
                onclick={() => goPage(page + 1)}>Next<ChevronRight size={15} /></button
              >
              <button
                class="button small"
                aria-label="Forward 10 pages"
                disabled={searching || (page + 1) * size >= result.total}
                onclick={() => goPage(page + 10)}>+10</button
              >
              <button
                class="button small"
                disabled={searching || (page + 1) * size >= result.total}
                onclick={() => goPage(Math.ceil(result.total / size) - 1)}>Last</button
              >
            </div>
          </div>{/if}
      {:else if section === 'trends'}
        <div class="page-heading">
          <div>
            <div class="eyebrow">THE LONG GAME</div>
            <h1>Your progression<span class="pink-dot">.</span></h1>
            <p>See how your retained score history changes over time.</p>
          </div>
        </div>
        {#if !entireHistory}<fieldset class="source-toggles">
            <legend>Score sources</legend><label
              ><input type="checkbox" bind:checked={filters.includeStable} />stable</label
            ><label><input type="checkbox" bind:checked={filters.includeLazer} />lazer</label>
          </fieldset>{/if}
        <div class="scope-actions">
          <label
            ><input type="checkbox" bind:checked={entireHistory} /> Full history for this player and mode</label
          >
          {#if entireHistory}<span class="muted">Both sources · Explorer filters paused</span
            >{:else}{@render filterSummary()}{/if}
        </div>
        <div class="analysis-controls">
          <label
            >Player<select bind:value={filters.player} onchange={markPlayer}
              ><option value="">Choose one player</option
              >{#each players as player (player.value)}<option value={player.value}
                  >{player.label}</option
                >{/each}</select
            ></label
          >
          <label
            >Gamemode<select bind:value={filters.mode}
              ><option value="0">osu!standard</option><option value="1">osu!taiko</option><option
                value="2">osu!catch</option
              ><option value="3">osu!mania</option><option value="">Choose one mode</option></select
            ></label
          ><label
            >Metric<select bind:value={metric}
              ><option value="stars">Average star rating</option><option value="pp"
                >Average calculated PP</option
              ><option value="accuracy">Average accuracy</option></select
            ></label
          ><label
            >Group by<select bind:value={bucket}
              ><option value="year">Year</option><option value="month">Month</option></select
            ></label
          ><label class="checkbox"
            ><input type="checkbox" bind:checked={unique} />Best result per map + mods in each
            period</label
          >
        </div>
        <div class="analysis-panel">
          <div class="panel-heading">
            <div>
              <h2>
                {metric === 'stars'
                  ? 'Average star rating'
                  : metric === 'pp'
                    ? 'Average PP'
                    : 'Average accuracy'}
              </h2>
              <p>
                {entireHistory ? 'Full history' : 'Explorer filters'} · {number(result.total)} retained
                plays · UTC · Select a period to see its scores
              </p>
            </div>
            <span class="sample-badge"
              >{sample ? 'SAMPLE VALUES' : library?.engine || 'NO LIBRARY'}</span
            >
          </div>
          {#if trendPoints.some((p) => p.value !== null)}<TrendChart
              onOpen={openPeriod}
              points={trendPoints}
              unit={metric === 'stars' ? '★' : metric === 'pp' ? 'pp' : '%'}
            />{:else}<div class="empty-state compact">
              <TrendingUp size={28} />
              <h2>
                {filters.mode === '' || !filters.player
                  ? 'Select a player and gamemode to see personal trends.'
                  : 'Build a picture of your progress.'}
              </h2>
              <p>Import scores with available calculations, or explore sample data.</p>
              {#if !catalog.count}<button class="button" onclick={demo}>Load sample library</button
                >{/if}
            </div>{/if}
        </div>
        <div class="insight-note">
          <Info size={17} />
          <p>
            These are averages of <strong>retained imported scores</strong>, not a complete record
            of every attempt. Stars are recalculated with one engine version, so an old play is
            measured on the same basis as a new one. Missing periods stay empty; unavailable values
            are excluded and counted below.
          </p>
        </div>
        {#if trendPoints.length}<CopyTable
            title={`Average ${metric} · ${selectedPlayerLabel} · ${bucket} UTC`}
            disabled={searching}
            columns={[
              { label: 'Period UTC' },
              { label: `Average ${metric}`, right: true },
              { label: 'Included scores', right: true },
              { label: 'Values unavailable', right: true },
            ]}
            rows={trendPoints.map((p) => [
              p.period,
              number(p.value, 2),
              String(p.count),
              String(p.missing),
            ])}
          />
          <div class="table-wrap">
            <table>
              <thead
                ><tr
                  ><th>Period UTC</th><th>Average {metric}</th><th>Included scores</th><th
                    >Values unavailable</th
                  ></tr
                ></thead
              ><tbody
                >{#each trendPoints as p (p.period)}<tr
                    ><td
                      ><button
                        class="text-button"
                        disabled={!p.count || searching}
                        onclick={() => openPeriod(p.period)}>{p.period} ↗</button
                      ></td
                    ><td class="numeric-accent">{number(p.value, 2)}</td><td>{p.count}</td><td
                      >{p.missing}</td
                    ></tr
                  >{/each}</tbody
              >
            </table>
          </div>{/if}
      {:else}
        <div class="settings-grid">
          <section class="settings-panel">
            <FolderOpen size={22} />
            <h2>Sources & exports</h2>
            <p>Read scores from stable and lazer, and choose where to save replay exports.</p>
            {#each gameSources as source, index (source)}<div class="source-row game-source">
                <span>{source.kind === 'stable' ? 'Stable' : 'Lazer'}</span><code
                  >{source.root}</code
                ><button class="text-button" onclick={editFolders}>Configure</button><button
                  class="text-button"
                  disabled={busy || !isDesktop}
                  onclick={() => scan(false, index)}>Rescan</button
                >
              </div>{/each}
            <div class="setting-actions">
              <button class="button small" onclick={() => addSource('stable')}
                >Add stable folder</button
              ><button class="button small" onclick={() => addSource('lazer')}
                >Add lazer folder</button
              >
            </div>
            <div class="source-row replay-folder-row">
              <label for="replay-folder">Replay exports</label><input
                id="replay-folder"
                aria-label="Default export folder"
                bind:value={replayFolder}
                placeholder="Ask on first export"
              />
              <button class="text-button" disabled={!isDesktop} onclick={chooseReplayFolder}
                >Choose folder</button
              >
              <button class="text-button" onclick={() => (replayFolder = '')}>Clear default</button>
            </div>
            <ReplaySettings desktop={isDesktop} bind:autoReveal={autoRevealReplay} />
            {#if replayWarning}<p class="muted">{replayWarning}</p>{/if}
            <details class="online-replay-settings">
              <summary>Online replays</summary>
              <label class="download-toggle"
                ><input type="checkbox" bind:checked={onlineEnabled} />Check online when a local
                replay is missing</label
              >
              <p class="muted">
                Checks visible scores in the background, including imported friends’ scores.
                Available replays download to your replay export folder. Some scores have no
                retained online replay or online score ID.
              </p>
              <a
                href="#osu-api-settings"
                onclick={(e) => {
                  e.preventDefault();
                  void showApiSettings();
                }}>Connect API</a
              >
              {#if onlineConnected}<button
                  class="text-button"
                  onclick={() => {
                    onlineWarning = '';
                    onlineEpoch++;
                  }}>Retry online checks</button
                >{/if}
              {#if onlineProgress.total > 0}<p class="muted" role="status">
                  {onlineProgressLabel}
                </p>{/if}
            </details>
            <DownloadPanel
              bind:automatic={automaticDownloads}
              bind:songs={downloadSongs}
              connectApi={showApiSettings}
              folders={downloadFolders}
              player={selectedPlayerLabel}
              status={queue}
              disabled={busy || sample}
              desktop={isDesktop}
              choose={chooseDownloadSongs}
              start={beginDownloads}
              pause={pauseQueue}
            />
            <div class="setting-actions">
              <button class="button" disabled={busy || !isDesktop} onclick={() => scan()}
                ><RefreshCw size={16} />Rescan all folders</button
              ><button
                class="text-button"
                disabled={busy || !isDesktop}
                onclick={() => scan(false, 'stable')}>Rescan stable only</button
              >
              <button
                class="text-button"
                disabled={busy || !isDesktop}
                onclick={() => scan(false, 'lazer')}>Rescan lazer only</button
              ><button class="text-button" disabled={busy || !isDesktop} onclick={() => scan(true)}
                >Recheck all map files</button
              >
            </div>
          </section>
          <section class="settings-panel">
            <Sun size={22} />
            <h2>Appearance & session</h2>
            <p>
              Theme, filters, sort order, and card/table preference are remembered on this device.
            </p>
            <label class="download-toggle">
              <input
                type="checkbox"
                checked={preferRomanized}
                onchange={(event) => {
                  preferRomanized = event.currentTarget.checked;
                  localStorage.setItem('sx-romanize-japanese', JSON.stringify(preferRomanized));
                }}
              />
              Romanize Japanese song titles and artist names
            </label>
            <div class="theme-grid">
              {#each themes as choice (choice.id)}<button
                  class:chosen={theme === choice.id}
                  class="theme-choice"
                  onclick={() => (theme = choice.id)}
                  ><span class="theme-swatches"
                    >{#each choice.colors as color, position (position)}<i
                        style={`background:${color}`}
                      ></i>{/each}</span
                  >{choice.name}</button
                >{/each}
            </div>
            <p class="theme-credit">
              Additional palettes inspired by <a
                href="https://github.com/monkeytypegame/monkeytype/blob/master/frontend/src/ts/constants/themes.ts"
                target="_blank"
                rel="noreferrer">Monkeytype themes</a
              >.
            </p>
            <button
              class="text-button"
              onclick={() => {
                filters = { ...defaultFilters };
                view = 'cards';
              }}>Reset browser preferences</button
            >
          </section>
          <section class="settings-panel" id="osu-api-settings">
            <Settings size={22} />
            <h2>osu! API connection</h2>
            <p>
              One connection for online replays and missing beatmap lookup. Your friends do not need
              to sign in.
            </p>
            <ol class="api-steps">
              <li>Sign in to your account on the osu! website.</li>
              <li>
                Open <a
                  href="https://osu.ppy.sh/home/account/edit#new-oauth-application"
                  target="_blank"
                  rel="noreferrer"
                  onclick={visitApiRegistration}
                  >https://osu.ppy.sh/home/account/edit#new-oauth-application</a
                >.
              </li>
              <li>Click <strong>New OAuth Application</strong>.</li>
              <li>
                Enter <strong>osu! Score Explorer</strong> under <strong>Application Name</strong>.
                Leave <strong>Application Callback URLs</strong> blank.
              </li>
              <li>Click <strong>Register application</strong>.</li>
              <li>
                Paste the <strong>Client ID</strong> below. Click
                <strong>Show client secret</strong>
                on osu! and paste the full value into <strong>Client Secret</strong>.
                <strong>Copy the secret before leaving the page.</strong> osu! only shows it once. Keep
                both values private.
              </li>
              <li>
                Click <strong>{onlineConnected ? 'Reconnect API' : 'Connect osu! API'}</strong> and look
                for “Connected for this session.”
              </li>
            </ol>
            <div class="download-api-fields">
              <label class="form-label"
                >Client ID<input
                  id="osu-api-client-id"
                  aria-label="osu API client ID"
                  bind:value={apiClientId}
                  inputmode="numeric"
                  autocomplete="off"
                  disabled={onlineConnecting}
                /></label
              >
              <label class="form-label"
                >Client Secret<input
                  aria-label="osu API client secret"
                  type="password"
                  bind:value={apiClientSecret}
                  placeholder={canReuseApiSecret
                    ? 'Saved client secret'
                    : 'Paste your client secret'}
                  autocomplete="off"
                  disabled={onlineConnecting}
                /></label
              >
            </div>
            <div class="setting-actions">
              <button
                class="button"
                disabled={!isDesktop ||
                  onlineConnecting ||
                  !apiClientId.trim() ||
                  (!apiClientSecret.trim() && !canReuseApiSecret)}
                onclick={connectReplays}
                >{onlineConnecting
                  ? 'Connecting…'
                  : onlineConnected
                    ? 'Reconnect API'
                    : 'Connect osu! API'}</button
              >
              {#if onlineConnected}<button
                  class="button"
                  disabled={onlineConnecting}
                  onclick={disconnectReplays}>Disconnect</button
                >{/if}
              {#if apiSaved}<button
                  class="text-button"
                  disabled={onlineConnecting}
                  onclick={forgetApi}>Forget saved connection</button
                >{/if}
            </div>
            <p role="status">
              {onlineConnected
                ? 'Connected for this session.'
                : 'Not connected. Local features work without an API connection.'}
            </p>
            <p class="muted">
              {#if onlineConnected && apiSaved}
                Details saved securely for this user account. The app reconnects automatically when
                you reopen it, including after an update.
              {:else if onlineConnected}
                This connection ends when you close the app. Your new details were not saved.
              {:else if apiSaved && savedApiClientId}
                Saved details are available. Connect to enable automatic reconnection.
              {:else if apiSaved}
                Unlock secure storage and reopen the app to use saved details.
              {:else}
                After you connect, the app uses your operating system’s secure storage to remember
                your details when available.
              {/if}
            </p>
            {#if onlineWarning}<p role="status">{onlineWarning}</p>{/if}
          </section>
          <section class="settings-panel">
            <Database size={22} />
            <h2>Library & calculations</h2>
            <label class="form-label"
              >PP calculator
              <select
                aria-label="PP calculator"
                value={calculator}
                disabled={!isDesktop || selectingCalculator || busy || sample}
                onchange={(e) => changeCalculator(e.currentTarget.value)}
              >
                <option value="lazer">Lazer 2026 rules · Rust port (default)</option>
                <option value="rosu">rosu-pp 4.0.1 · previous rules</option>
              </select>
            </label>
            <p>
              Each calculator keeps its own results. Switching preserves your saved rosu PP. Missing
              lazer results are calculated in the background from exact installed maps.
            </p>
            {#if calculationProgress?.message && calculator === 'lazer'}<p
                class="muted"
                role="status"
              >
                {calculationProgress.message}
              </p>{/if}
            <dl>
              <dt>Engine</dt>
              <dd>{library?.engine || 'rosu-pp 4.0.1'}</dd>
              <dt>Last import</dt>
              <dd>
                {library?.importedAt
                  ? new Date(library.importedAt).toLocaleString()
                  : 'Not imported'}
              </dd>
              <dt>Artwork policy</dt>
              <dd>Read from Songs or lazer’s file store. No copied backgrounds.</dd>
            </dl>
            <AccountLinks
              accounts={library?.playerAccounts ?? []}
              namedScores={catalog.names}
              disabled={!isDesktop || busy || sample}
              onLibrary={replaceAccounts}
              onRefresh={(id) => refreshIdentity(id, true)}
            />
            <dl>
              <dt>Stable records</dt>
              <dd>{number(library?.stableScores ?? 0)}</dd>
              <dt>Lazer records</dt>
              <dd>{number(library?.lazerScores ?? 0)}</dd>
              <dt>Native lazer plays</dt>
              <dd>{number(library?.nativeLazerScores ?? 0)}</dd>
              <dt>Matched duplicates</dt>
              <dd>{number(library?.mergedDuplicates ?? 0)}</dd>
            </dl>
            <p>
              Stable and lazer import, reversible duplicate links, cached calculations, score
              exploration, and progression are connected. Recover missing beatmaps through no-video
              downloads, with catalog IDs or osu! API lookup and automatic score updates.
            </p>
            <button
              class="button"
              onclick={() => {
                demo();
                section = 'explore';
              }}>Explore sample data<ArrowUpRight size={16} /></button
            >{#if sample}<button class="text-button" onclick={returnToLibrary}
                >Return to imported library</button
              >{/if}
          </section>
        </div>
        {#if library?.warnings.length}<div class="settings-panel">
            <h2>Import notices</h2>
            {#each library.warnings as warning, index (index)}<p>{warning}</p>{/each}
          </div>{/if}
      {/if}
      <footer class="content-footer">
        <span>Built for the scores you almost forgot.</span><span
          >Score Explorer <span class="middot">/</span>
          {sample ? 'Sample mode' : isDesktop ? 'Desktop preview' : 'Browser preview'}</span
        >
      </footer>
    </div>
  </main>
</div>

{#if importing}<div class="modal-backdrop" role="presentation">
    <dialog
      use:showDialog
      oncancel={(e) => {
        if (busy) e.preventDefault();
        else importing = false;
      }}
      class="modal"
      aria-modal="true"
      aria-labelledby="import-title"
      tabindex="-1"
    >
      <div class="modal-heading">
        <div>
          <span class="eyebrow">CONNECT YOUR HISTORY</span>
          <h2 id="import-title">Import your score libraries</h2>
        </div>
        <button
          class="icon-button"
          aria-label="Close import dialog"
          disabled={busy}
          onclick={() => (importing = false)}><X size={20} /></button
        >
      </div>
      <p>
        Add as many stable and lazer folders as you use. Each stable install can have its own Songs
        folder. Removing a path keeps its imported score history.
      </p>
      {#each draftSources as source, i (source)}<div class="install-entry">
          <div class="install-heading">
            <label
              >Client<select aria-label={`Client for folder ${i + 1}`} bind:value={source.kind}
                ><option value="stable">stable</option><option value="lazer">lazer</option></select
              ></label
            ><button
              class="text-button"
              aria-label={`Remove folder ${i + 1}`}
              onclick={() => draftSources.splice(i, 1)}>Remove</button
            >
          </div>
          <label class="form-label"
            >Game folder {i + 1}
            <div class="path-input">
              <input
                aria-label={`Game folder ${i + 1}`}
                bind:value={source.root}
                placeholder={source.kind === 'stable'
                  ? 'Folder containing scores.db'
                  : 'Folder containing client.realm'}
              /><button
                class="icon-button"
                aria-label={`Choose game folder ${i + 1}`}
                onclick={() => choose(i, 'root')}
                disabled={!isDesktop}><FolderOpen size={18} /></button
              >
            </div></label
          >
          {#if source.kind === 'stable'}<label class="form-label"
              >Custom Songs folder <span class="muted">optional</span>
              <div class="path-input">
                <input
                  aria-label={`Songs folder ${i + 1}`}
                  bind:value={source.songs}
                  placeholder="Defaults to this install’s Songs folder"
                /><button
                  class="icon-button"
                  aria-label={`Choose Songs folder ${i + 1}`}
                  onclick={() => choose(i, 'songs')}
                  disabled={!isDesktop}><FolderOpen size={18} /></button
                >
              </div></label
            >{/if}
        </div>{/each}
      <DownloadPanel
        bind:automatic={draftAutomatic}
        bind:songs={draftSongs}
        connectApi={showApiSettings}
        folders={downloadFolders}
        player={selectedPlayerLabel}
        status={queue}
        disabled={busy || sample}
        desktop={isDesktop}
        choose={chooseDownloadSongs}
        start={beginDownloads}
        pause={pauseQueue}
      />
      <div class="setting-actions">
        <button class="button" disabled={busy} onclick={() => addSource('stable')}
          >Add stable folder</button
        ><button class="button" onclick={() => addSource('lazer')}>Add lazer folder</button>
      </div>
      <div class="insight-note">
        <Info size={17} />
        <p>
          The first import calculates supported plays in all four modes. Saved PP and stars are
          reused on later imports. Close osu!lazer during a changed-source import so a consistent
          read-only snapshot can be taken.
        </p>
      </div>
      {#if !isDesktop}<p class="muted">
          Run the Tauri desktop app to access local game files. You can explore the sample library
          here.
        </p>{/if}
      <div class="modal-actions">
        {#if folderError}<p role="alert" class="notice error">{folderError}</p>{/if}
        <button class="button" disabled={busy} onclick={() => (importing = false)}>Discard</button
        ><button class="button" disabled={!isDesktop || busy} onclick={() => saveFolders()}
          >Save folders</button
        ><button
          class="button primary"
          disabled={!isDesktop ||
            !draftSources.some((s) => s.root.trim()) ||
            busy ||
            queue?.running}
          onclick={() => saveFolders(true)}><Database size={16} />Import scores</button
        >
      </div>
    </dialog>
  </div>{/if}
{#if selected}
  {@const replayExport = replayExports.get(selected.id)}
  <div class="modal-backdrop" role="presentation">
    <dialog
      use:showDialog
      oncancel={() => (selected = null)}
      class="modal score-details"
      aria-modal="true"
      aria-labelledby="score-title"
      tabindex="-1"
    >
      <div class="detail-art">
        <Artwork id={selected.id} available={selected.hasArtwork} />
        <div class="card-shade"></div>
        <button
          class="icon-button detail-close"
          aria-label="Close score details"
          onclick={() => (selected = null)}><X size={20} /></button
        >
        <div class="detail-title">
          <span class="eyebrow">{songArtist(selected)}</span>
          <h2 id="score-title">{songTitle(selected)}</h2>
          <p>{selected.difficulty} · mapped by {selected.mapper || 'unknown'}</p>
        </div>
      </div>
      <div class="detail-content">
        <div class="detail-pills">
          {#if selectedWebsite}<a
              class="button small"
              href={selectedWebsite.url}
              target="_blank"
              rel="noreferrer"
              onclick={(e) => selected && visitScore(e, selected)}
              ><ArrowUpRight size={14} />View on osu!</a
            >{/if}
          <button
            class="button small"
            disabled={!isDesktop || loadingSong}
            onclick={() => selected && playSong(selected)}
            >{loadingSong ? 'Finding audio…' : 'Play song'}</button
          >
          {#if replayIds.has(selected.id) || (onlineEnabled && onlineConnected && onlineReplays.get(selected.id)?.state === 'available')}<button
              class="button small"
              disabled={!!exporting}
              onclick={() => selected && downloadReplay(selected)}
              ><Download size={14} />{exporting === selected.id
                ? 'Saving…'
                : replayIds.has(selected.id)
                  ? 'Export replay (.osr)'
                  : 'Download online replay (.osr)'}</button
            >
            {#if !replayExport && !sample}
              <button
                class="button small"
                disabled={!!exporting || !isDesktop}
                title="Export this replay, then open it using your chosen osu! launcher"
                onclick={() => selected && downloadReplay(selected, true)}
                ><ArrowUpRight size={14} />Open in osu!</button
              >
            {/if}
          {/if}
          {#if !replayIds.has(selected.id)}<p class="muted">
              {onlineEnabled && onlineConnected
                ? onlineReplays.get(selected.id)?.message ||
                  (onlineChecking
                    ? 'Checking for an online replay…'
                    : 'Online replay not checked yet.')
                : 'No local replay found. Connect online replays in Settings to check osu!.'}
            </p>{/if}
          <span class="mod-badge">{scoreMods(selected)}</span><span class="stars"
            >★ {number(selected.stars, 2)}</span
          >{#if selected.fc}<span class="sample-badge">FULL COMBO</span>{/if}<span class="muted"
            >{selected.source} · {selected.player}</span
          >
        </div>
        {#if replayExport && !sample}
          <ReplayActions path={replayExport} desktop={isDesktop} />
        {/if}
        {#if exportFeedback?.id === selected.id}<p role="status">{exportFeedback.text}</p>{/if}
        <div class="detail-metrics">
          <div><span>Calculated PP</span><strong>{number(selected.pp, 1)}</strong></div>
          <div><span>PP if FC</span><strong class="pink">{number(selected.fcPp, 1)}</strong></div>
          <div><span>Accuracy</span><strong>{number(selected.accuracy, 2)}%</strong></div>
        </div>
        <div class="setting-actions">
          {#if isPinned(selected)}
            <button
              class="button small"
              onclick={() => {
                if (!selected) return;
                filters.player = playerKey(selected);
                filters.mode = String(selected.mode);
                markPlayer();
                selected = null;
                section = 'retry';
              }}><Check size={15} />Pinned · Open retry list</button
            >
          {:else}
            <button
              class="button small"
              onclick={() => {
                if (selected) retryLists = pinRetry(retryLists, selected, sample);
              }}><Target size={15} />Add to retry list</button
            >
          {/if}
        </div>
        <Attempts {client} {revision} score={selected} onOpen={(score) => (selected = score)} />
        {#if songMessage}<p role="status">{songMessage}</p>{/if}
        <dl class="score-facts">
          <dt>Combo</dt>
          <dd>{number(selected.combo)} / {number(selected.maxCombo)}</dd>
          <dt>300 / 100 / 50 / miss</dt>
          <dd>{selected.n300} / {selected.n100} / {selected.n50} / {selected.misses}</dd>
          <dt>Geki / katu (mode-specific)</dt>
          <dd>{selected.nGeki ?? 0} / {selected.nKatu ?? 0}</dd>
          <dt>Raw score</dt>
          <dd>{number(selected.rawScore)}</dd>
          <dt>Played (UTC)</dt>
          <dd>{new Date(selected.date).toLocaleString(undefined, { timeZone: 'UTC' })} UTC</dd>
          <dt>Estimated FC gain per play</dt>
          <dd>{gainLabel(selected)} pp</dd>
          <dt>Status</dt>
          <dd>{selected.status}</dd>
          <dt>Ruleset</dt>
          <dd>
            {['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'][selected.mode] ||
              selected.mode}
          </dd>
          <dt>Exact map revision</dt>
          <dd class="hash">{selected.mapHash}</dd>
        </dl>
        <div class="insight-note">
          <Info size={17} />
          <p>
            {sample ? 'Sample values are illustrative. ' : ''}{selected.mode === 0
              ? 'FC estimates replace misses with 300s, keep 100s and 50s, and use full combo.'
              : selected.mode === 1
                ? 'FC estimates replace misses with great hits and retain existing ok hits.'
                : selected.mode === 2
                  ? 'FC estimates restore missed fruits and droplets; tiny droplet misses are retained.'
                  : 'FC estimates replace misses with MAX judgments while retaining other judgments. Mania PP depends on accuracy rather than combo alone.'}
            These are hypothetical results, not awarded account PP.
          </p>
        </div>
      </div>
    </dialog>
  </div>{/if}
