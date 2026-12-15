export type Score = {
  playerId?: number;
  legacyOnlineId?: string | null;
  soloOnlineId?: string | null;
  calculationVersion?: string;
  id: string;
  mapHash: string;
  player: string;
  date: string;
  mode: number;
  title: string;
  artist: string;
  titleRomanized?: string;
  artistRomanized?: string;
  difficulty: string;
  mapper: string;
  mods: number;
  n300: number;
  n100: number;
  n50: number;
  misses: number;
  nGeki?: number;
  nKatu?: number;
  combo: number;
  maxCombo: number | null;
  rawScore: number;
  accuracy: number | null;
  fc: boolean;
  ss: boolean;
  stars: number | null;
  pp: number | null;
  fcPp: number | null;
  source: 'stable' | 'lazer';
  status: string;
  hasArtwork: boolean;
  sources?: ('stable' | 'lazer')[];
  playerAliases?: string[];
  modsDisplay?: string;
  modsJson?: string;
  gameplayLazer?: boolean;
};

export function displaySongName(
  original: string,
  romanized: string | undefined,
  preferRomanized: boolean,
) {
  if ((preferRomanized || !original.trim()) && romanized?.trim()) return romanized;
  return original;
}

export function scoreSearchText(score: Score): string {
  return [
    score.artist,
    score.title,
    score.artistRomanized,
    score.titleRomanized,
    score.difficulty,
    score.mapper,
    score.mapHash,
  ]
    .join(' ')
    .toLocaleLowerCase();
}

export type Library = {
  playerAccounts?: PlayerAccount[];
  calculator?: string;
  gameSources?: GameSource[];
  scores: Score[];
  warnings: string[];
  engine: string;
  importedAt: string | null;
  defaultPlayer: string | null;
  reused: number;
  calculated: number;
  unchanged: number;
  newScores: number;
  sourceUnchanged: boolean;
  scanMs: number;
  stableScores: number;
  lazerScores: number;
  mergedDuplicates: number;
  nativeLazerScores: number;
  lazerRoot?: string | null;
};
export type GameSource = { kind: 'stable' | 'lazer'; root: string; songs: string | null };
export type PlayerAccount = { id: number; name: string; aliases: string[] };
export function playerKey(score: Score): string {
  return score.playerId && score.playerId > 1
    ? `id:${score.playerId}`
    : `name:${score.player.trim().toLowerCase()}`;
}
export function matchesPlayer(score: Score, filter: string): boolean {
  if (filter.startsWith('id:') || filter.startsWith('name:')) return playerKey(score) === filter;
  const name = filter.trim().toLowerCase();
  return [score.player, ...(score.playerAliases || [])].some(
    (v) => v.trim().toLowerCase() === name,
  );
}
export function playerChoices(
  scores: Score[],
  accounts: PlayerAccount[] = [],
): { value: string; label: string; names: string[] }[] {
  const known = new Map(accounts.map((a) => [a.id, a]));
  const choices = new Map<
    string,
    { value: string; label: string; names: Set<string>; date: string }
  >();
  for (const s of scores) {
    const account = s.playerId && s.playerId > 1 ? known.get(s.playerId) : undefined;
    const key = playerKey(s);
    let c = choices.get(key);
    if (!c) {
      c = { value: key, label: account?.name || s.player, names: new Set(), date: s.date };
      choices.set(key, c);
    }
    c.names.add(s.player);
    for (const name of s.playerAliases ?? []) c.names.add(name);
    for (const name of account?.aliases ?? []) c.names.add(name);
    if (
      !account &&
      (s.date > c.date ||
        (s.player.toLowerCase() === c.label.toLowerCase() && s.player === s.player.toLowerCase()))
    ) {
      c.label = s.player;
      c.date = s.date;
    }
  }
  const labels = new Map<string, number>();
  for (const c of choices.values())
    labels.set(c.label.toLowerCase(), (labels.get(c.label.toLowerCase()) || 0) + 1);
  return [...choices.values()]
    .map((c) => ({
      ...c,
      label:
        labels.get(c.label.toLowerCase())! > 1
          ? `${c.label} (${c.value.startsWith('id:') ? 'ID ' + c.value.slice(3) : 'unlinked'})`
          : c.label,
      names: [...c.names],
    }))
    .sort((a, b) => a.label.localeCompare(b.label));
}
export function clampPage(page: number, total: number, size: number): number {
  return Math.max(0, Math.min(Math.max(0, Math.ceil(total / size) - 1), Math.trunc(page)));
}
export type Filters = {
  search: string;
  preset: string;
  sort: string;
  player: string;
  mode: string;
  minStars: number;
  maxStars: number | null;
  maxMisses: number | null;
  mod: string;
  modMatch: 'exact' | 'contains' | 'exclude';
  excludedMods: string[];
  ascending: boolean;
  bestPerMap: boolean;
  hideCleared: '' | 'same' | 'any';
  minPp: number | null;
  maxPp: number | null;
  minAccuracy: number | null;
  maxAccuracy: number | null;
  from: string;
  to: string;
  includeStable: boolean;
  includeLazer: boolean;
  maxNon300: number | null;
};
export const defaultFilters: Filters = {
  search: '',
  preset: 'all',
  sort: 'pp',
  player: '',
  mode: '0',
  minStars: 0,
  maxStars: null,
  maxMisses: null,
  mod: '',
  modMatch: 'exact',
  excludedMods: [],
  ascending: false,
  bestPerMap: false,
  hideCleared: '',
  minPp: null,
  maxPp: null,
  minAccuracy: null,
  maxAccuracy: null,
  from: '',
  to: '',
  includeStable: true,
  includeLazer: true,
  maxNon300: null,
};

export function hitBreakdown(s: Score): { text: string; label: string } {
  const counts =
    s.mode === 3
      ? [s.nGeki ?? 0, s.n300, s.nKatu ?? 0, s.n100, s.n50]
      : s.mode === 1
        ? [s.n300, s.n100]
        : s.mode === 2
          ? [s.n300, s.n100, s.n50, s.nKatu ?? 0]
          : [s.n300, s.n100, s.n50];
  const labels =
    s.mode === 3
      ? ['MAX', '300', '200', '100', '50']
      : s.mode === 1
        ? ['300', '100']
        : s.mode === 2
          ? ['fruits', 'droplets', 'tiny droplets', 'tiny droplet misses']
          : ['300', '100', '50'];
  return {
    text: `${counts.join(' / ')} · ${s.misses}× miss`,
    label: `${counts.map((n, i) => `${labels[i]}: ${n}`).join(', ')}; misses: ${s.misses}`,
  };
}
export function non300(s: Score): number {
  return s.mode === 2
    ? (s.nKatu ?? 0) + s.misses
    : s.mode === 1
      ? s.n100 + s.misses
      : s.n100 + s.n50 + s.misses + (s.mode === 3 ? (s.nKatu ?? 0) : 0);
}
// Stable uses a bitset. NC implies DT and PF implies SD in the file format.
const flags = [
  'NF',
  'EZ',
  'TD',
  'HD',
  'HR',
  'SD',
  'DT',
  'RX',
  'HT',
  'NC',
  'FL',
  'AT',
  'SO',
  'AP',
  'PF',
  '4K',
  '5K',
  '6K',
  '7K',
  '8K',
  'FI',
  'RD',
  'CN',
  'TP',
  '9K',
  'CO',
  '1K',
  '3K',
  '2K',
  'V2',
  'MR',
];
function stableMods(bits: number): string[] {
  const names = flags.filter(
    (_, i) => bits & (1 << i) && !(i === 6 && bits & 512) && !(i === 5 && bits & 16384),
  );
  if (bits >>> 31) names.push('??');
  return names;
}
export function modLabel(bits: number) {
  return stableMods(bits).join('') || 'NM';
}
const canonicalName = (s: string) => s.toUpperCase().replace(/^K([1-9])$/, '$1K');
function ordered(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(ordered);
  if (!value || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value)
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([k, v]) => [k, ordered(v)]),
  );
}
const parsed = new WeakMap<Score, { names: string[]; key: string }>();
function modsFor(s: Score) {
  const cached = parsed.get(s);
  if (cached) return cached;
  let mods: [string, unknown][] = [];
  if (s.modsJson) {
    try {
      const data = JSON.parse(s.modsJson);
      mods = data.map((m: { acronym: string; settings?: unknown }) => [
        canonicalName(m.acronym),
        ordered(m.settings ?? {}),
      ]);
    } catch {
      mods = [['??', s.modsJson]];
    }
  }
  if (!mods.length) {
    const labels =
      s.modsDisplay && s.modsDisplay !== 'NM'
        ? s.modsDisplay.match(/.{1,2}/g) || []
        : stableMods(s.mods);
    mods = labels.map((m) => [canonicalName(m), {}]);
  }
  const names = mods.map(([name]) => name);
  const result = { names, key: JSON.stringify(mods.sort(([a], [b]) => a.localeCompare(b))) };
  parsed.set(s, result);
  return result;
}
export function scoreMods(s: Score) {
  return modsFor(s).names.join('') || 'NM';
}
export function modNames(s: Score) {
  return modsFor(s).names;
}
export function comparisonKey(s: Score, anyMods = false) {
  const map = `${s.mode}:${s.mapHash.toLowerCase() || s.id}`;
  return anyMods ? map : `${map}:${Number(!!s.gameplayLazer)}:${modsFor(s).key}`;
}
export function attemptKey(s: Score, anyMods = false) {
  return JSON.stringify([playerKey(s), comparisonKey(s, anyMods)]);
}
export function fcGain(s: Score) {
  return s.pp === null || s.fcPp === null ? null : s.fcPp - s.pp;
}
export function gainLabel(s: Score) {
  const n = fcGain(s);
  return n === null ? '—' : (n > 0 ? '+' : '') + n.toFixed(1);
}
function matchesMods(s: Score, f: Filters, want: string[]) {
  const present = modNames(s);
  if (f.excludedMods.some((m) => present.includes(m))) return false;
  if (!f.mod) return true;
  if (f.mod === 'NM') return f.modMatch === 'exclude' ? present.length > 0 : !present.length;
  if (f.modMatch === 'exclude') return !want.some((m) => present.includes(m));
  return (
    (f.modMatch === 'contains' || present.length === want.length) &&
    want.every((m) => present.includes(m))
  );
}
function inRange(value: number | null, min: number | null, max: number | null) {
  return (
    (min == null && max == null) ||
    (value !== null && (min == null || value >= min) && (max == null || value <= max))
  );
}
export function filterScores(scores: Score[], f: Filters): Score[] {
  const terms = f.search.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
  const want = f.mod.match(/.{1,2}/g)?.map(canonicalName) ?? [];
  const cleared = new Map<string, number>();
  if (f.hideCleared)
    for (const s of scores)
      if (s.fc) {
        const key = attemptKey(s, f.hideCleared === 'any');
        cleared.set(key, Math.max(cleared.get(key) ?? -Infinity, Date.parse(s.date)));
      }
  const selected = scores.filter((s) => {
    const sources = s.sources?.length ? s.sources : [s.source];
    if (!sources.some((source) => (source === 'stable' ? f.includeStable : f.includeLazer)))
      return false;
    if (f.mode !== '' && s.mode !== Number(f.mode)) return false;
    if (f.player && !matchesPlayer(s, f.player)) return false;
    if (terms.length) {
      const haystack = scoreSearchText(s);
      if (!terms.every((term) => haystack.includes(term))) return false;
    }
    if (f.minStars > 0 && (s.stars === null || s.stars < f.minStars)) return false;
    if (f.maxStars != null && (s.stars === null || s.stars > f.maxStars)) return false;
    if (f.maxMisses !== null && (s.misses < 1 || s.misses > f.maxMisses)) return false;
    if ((f.mod || f.excludedMods.length) && !matchesMods(s, f, want)) return false;
    if (!inRange(s.pp, f.minPp, f.maxPp) || !inRange(s.accuracy, f.minAccuracy, f.maxAccuracy))
      return false;
    if (
      f.hideCleared &&
      !s.fc &&
      (cleared.get(attemptKey(s, f.hideCleared === 'any')) ?? -Infinity) > Date.parse(s.date)
    )
      return false;
    if (f.maxNon300 !== null && (s.ss || non300(s) < 1 || non300(s) > f.maxNon300)) return false;
    if ((f.from && s.date.slice(0, 10) < f.from) || (f.to && s.date.slice(0, 10) > f.to))
      return false;
    return (
      f.preset === 'all' ||
      (f.preset === 'oneMiss' && s.misses === 1) ||
      (f.preset === 'ssChoke' && !s.ss && non300(s) > 0 && non300(s) <= (f.maxNon300 ?? 1)) ||
      (f.preset === 'fc' && s.fc) ||
      (f.preset === 'ss' && s.ss) ||
      (f.preset === 'comboChoke' &&
        s.misses === 0 &&
        !s.fc &&
        s.maxCombo !== null &&
        s.combo < s.maxCombo)
    );
  });
  const value = (s: Score): number | null => {
    switch (f.sort) {
      case 'date':
        return Date.parse(s.date);
      case 'gain':
        return fcGain(s);
      case 'stars':
      case 'accuracy':
      case 'fcPp':
        return s[f.sort];
      default:
        return s.pp;
    }
  };
  const compare = (a: Score, b: Score, ascending: boolean) => {
    const x = value(a),
      y = value(b);
    if ((x === null) !== (y === null)) return x === null ? 1 : -1;
    return (
      ((x ?? 0) - (y ?? 0)) * (ascending ? 1 : -1) ||
      b.date.localeCompare(a.date) ||
      a.id.localeCompare(b.id)
    );
  };
  let rows = selected;
  if (f.bestPerMap) {
    const best = new Map<string, Score>();
    for (const s of selected) {
      const key = attemptKey(s, true);
      const current = best.get(key);
      if (!current || compare(s, current, false) < 0) best.set(key, s);
    }
    rows = [...best.values()];
  }
  return rows.sort((a, b) => compare(a, b, f.ascending));
}
export type Metric = 'stars' | 'pp' | 'accuracy';
export type Drill = { period: string; metric: Metric; unique: boolean };
function periodRows(rows: Score[], metric: Metric, unique: boolean) {
  if (!unique) return rows;
  const best = new Map<string, Score>();
  for (const row of rows) {
    const key = attemptKey(row);
    const previous = best.get(key);
    if (!previous || (row[metric] ?? -Infinity) > (previous[metric] ?? -Infinity))
      best.set(key, row);
  }
  return [...best.values()];
}
export function resultsFor(scores: Score[], filters: Filters, drill?: Drill | null) {
  const rows = filterScores(scores, filters);
  if (!drill) return rows;
  const { period, metric, unique } = drill;
  return periodRows(
    rows.filter((s) => s.date.startsWith(period)),
    metric,
    unique,
  ).filter((s) => Number.isFinite(s[metric]));
}
export type TrendPoint = { period: string; value: number | null; count: number; missing: number };
export function trends(
  scores: Score[],
  metric: 'stars' | 'pp' | 'accuracy',
  bucket: 'year' | 'month',
  unique: boolean,
): TrendPoint[] {
  if (!scores.length) return [];
  const groups = new Map<string, Score[]>();
  for (const s of scores) {
    const key = s.date.slice(0, bucket === 'year' ? 4 : 7);
    const group = groups.get(key);
    if (group) group.push(s);
    else groups.set(key, [s]);
  }
  const keys = [...groups.keys()].sort();
  const cursor = new Date(`${keys[0]}${bucket === 'year' ? '-01' : ''}-01T00:00:00Z`);
  const end = keys.at(-1)!;
  const points: TrendPoint[] = [];
  while (cursor.toISOString().slice(0, bucket === 'year' ? 4 : 7) <= end) {
    const period = cursor.toISOString().slice(0, bucket === 'year' ? 4 : 7);
    const rows = periodRows(groups.get(period) ?? [], metric, unique);
    const vals = rows
      .map((s) => s[metric])
      .filter((n): n is number => n !== null && Number.isFinite(n));
    points.push({
      period,
      value: vals.length ? vals.reduce((a, b) => a + b, 0) / vals.length : null,
      count: vals.length,
      missing: rows.length - vals.length,
    });
    if (bucket === 'year') cursor.setUTCFullYear(cursor.getUTCFullYear() + 1);
    else cursor.setUTCMonth(cursor.getUTCMonth() + 1);
  }
  return points;
}

// For future adapters: IDs from different namespaces must never collide.
export type Identity = {
  origin: 'stable' | 'lazer';
  ruleset: number;
  mapHash: string;
  legacyId?: string;
  onlineId?: string;
};
export function strongIdentity(s: Identity): string | null {
  if (s.legacyId && /^[1-9]\d*$/.test(s.legacyId))
    return `legacy:${s.ruleset}:${s.mapHash}:${s.legacyId}`;
  if (s.onlineId && /^[1-9]\d*$/.test(s.onlineId))
    return `solo:${s.ruleset}:${s.mapHash}:${s.onlineId}`;
  return null;
}

export function scoreWebsiteLink(s: Score) {
  const valid = (id?: string | null): id is string =>
    !!id && /^[1-9][0-9]*$/.test(id) && BigInt(id) < 9223372036854775807n;
  const modes = ['osu', 'taiko', 'fruits', 'mania'];
  if (!modes[s.mode]) return null;
  if (valid(s.soloOnlineId))
    return {
      url: `https://osu.ppy.sh/scores/${s.soloOnlineId}`,
      scoreId: s.soloOnlineId,
      mode: s.mode,
      legacy: false,
    };
  if (valid(s.legacyOnlineId))
    return {
      url: `https://osu.ppy.sh/scores/${modes[s.mode]}/${s.legacyOnlineId}`,
      scoreId: s.legacyOnlineId,
      mode: s.mode,
      legacy: true,
    };
  return null;
}
