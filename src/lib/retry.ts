import { attemptKey, matchesPlayer, playerKey, type Score } from './model';

const storageKey = 'sx-retry-lists-v1';
const day = 86_400_000;
const recentDays = 120;
const currentDays = 30;
const minDistinctMaps = 6;
const defaultMargin = 0.15;
const maxSuggestions = 5;

export type RetryPin = {
  key: string;
  scoreId: string;
  title: string;
  titleRomanized?: string;
  difficulty: string;
  date: string;
  note: string;
  done: boolean;
};
export type RetryListState = {
  pins: RetryPin[];
  dismissed: string[];
  anyMods: boolean;
  maxStars: number | null;
};
export type RetryLists = Record<string, RetryListState>;
export const emptyRetryList: RetryListState = {
  pins: [],
  dismissed: [],
  anyMods: false,
  maxStars: null,
};

export function retryScope(player: string, mode: string, sample: boolean): string {
  const identity = /^(name|id):/.test(player) ? player : 'name:' + player.trim().toLowerCase();
  return JSON.stringify([sample, mode, identity]);
}

export function readRetryLists(storage?: Storage): RetryLists {
  try {
    const saved: unknown = JSON.parse((storage ?? localStorage).getItem(storageKey) ?? '{}');
    return saved && typeof saved === 'object' && !Array.isArray(saved) ? (saved as RetryLists) : {};
  } catch {
    return {};
  }
}

export function writeRetryLists(lists: RetryLists, storage?: Storage): boolean {
  try {
    (storage ?? localStorage).setItem(storageKey, JSON.stringify(lists));
    return true;
  } catch {
    return false;
  }
}

// Only move a goal when its original score is present on both sides of a
// manual link change. A shared alias alone never transfers a player's notes.
export function reassignRetryPins(lists: RetryLists, before: Score[], after: Score[]): RetryLists {
  const wanted = new Set(Object.values(lists).flatMap((l) => l.pins.map((p) => p.scoreId)));
  if (!wanted.size) return lists;
  const oldScores = new Map(before.filter((s) => wanted.has(s.id)).map((s) => [s.id, s]));
  const next = { ...lists };
  for (const score of after) {
    const old = oldScores.get(score.id);
    if (!old || playerKey(old) === playerKey(score) || old.mode !== score.mode) continue;
    const source = retryScope(playerKey(old), String(old.mode), false);
    const target = retryScope(playerKey(score), String(score.mode), false);
    const origin = next[source];
    const pin = origin?.pins.find((p) => p.scoreId === old.id && p.key === attemptKey(old));
    if (!pin) continue;
    const destination = next[target] ?? emptyRetryList;
    const key = attemptKey(score);
    // Preserve both original notes if the destination already has this goal.
    if (destination.pins.some((p) => p.key === key)) continue;
    next[source] = { ...origin, pins: origin.pins.filter((p) => p !== pin) };
    next[target] = { ...destination, pins: [...destination.pins, { ...pin, key }] };
  }
  return next;
}

export function pinRetry(lists: RetryLists, score: Score, sample: boolean): RetryLists {
  const scope = retryScope(playerKey(score), String(score.mode), sample);
  const list = lists[scope] ?? emptyRetryList;
  const key = attemptKey(score);
  if (list.pins.some((pin) => pin.key === key)) return lists;
  const pin: RetryPin = {
    key,
    scoreId: score.id,
    title: score.title,
    titleRomanized: score.titleRomanized,
    difficulty: score.difficulty,
    date: score.date,
    note: '',
    done: false,
  };
  return { ...lists, [scope]: { ...list, pins: [...list.pins, pin] } };
}

export type RetryOptions = {
  player: string;
  mode: string;
  sample: boolean;
  now: number;
  list: RetryListState;
};
type SkillBand = {
  label: string;
  maps: number;
  comfortable: number | null;
  ceiling: number | null;
};
type RetrySuggestion = {
  score: Score;
  attempts: number;
  lastPlayed: string;
  ceiling: number;
  manualLimit: boolean;
};
type PinStatus = {
  key: string;
  target?: Score;
  fc?: Score;
};
export type RetryReport = {
  bands: SkillBand[];
  suggestions: RetrySuggestion[];
  pins: PinStatus[];
};

const keyMods = [25, 26, 28, 27, 15, 16, 17, 18, 19, 24];

function skillGroup(score: Score): { key: string; label: string } {
  let speed = score.mods & (64 | 512) ? 1.5 : score.mods & 256 ? 0.75 : 1;
  const differences = new Set<string>();
  if (score.mods & 2) differences.add('EZ');
  if (score.mods & 16) differences.add('HR');
  if (score.mods & 1024) differences.add('FL');
  if (score.mode === 3) {
    for (const [keys, bit] of keyMods.entries())
      if (score.mods & (1 << bit)) differences.add(keys ? keys + 'K' : 'Co-op');
  }
  let details = '';
  if (score.modsJson) {
    try {
      const parsed: unknown = JSON.parse(score.modsJson);
      if (Array.isArray(parsed)) {
        const other: [string, string][] = [];
        for (const { acronym, settings } of parsed) {
          if (['DT', 'NC', 'HT', 'DC'].includes(acronym)) {
            const defaultSpeed = acronym === 'DT' || acronym === 'NC' ? 1.5 : 0.75;
            speed = Number.isFinite(settings?.speed_change) ? settings.speed_change : defaultSpeed;
          } else if (/^(?:[1-9]K|CO|EZ|HR|FL)$/.test(acronym)) {
            differences.add(acronym === 'CO' ? 'Co-op' : acronym);
          } else if (typeof acronym === 'string' && acronym !== 'CL' && acronym !== 'HD') {
            const changes = Object.entries(settings ?? {}).sort(([a], [b]) => a.localeCompare(b));
            if (changes.length || acronym === 'DA') {
              differences.add(acronym);
              other.push([acronym, JSON.stringify(changes)]);
            }
          }
        }
        details = JSON.stringify(other.sort(([a], [b]) => a.localeCompare(b)));
      }
    } catch {
      details = score.modsJson;
    }
  }
  const mods = [...differences].sort().join(' + ');
  return {
    key: JSON.stringify([speed, mods, details === '[]' ? '' : details]),
    label: [speed === 1 ? 'Normal speed' : speed + '× speed', mods].filter(Boolean).join(' · '),
  };
}

function rated(score: Score): score is Score & { stars: number } {
  return score.stars !== null && Number.isFinite(score.stars) && score.stars > 0;
}

function isClose(score: Score): boolean {
  const longCombo =
    score.maxCombo !== null && score.maxCombo > 0 && score.combo >= 0.85 * score.maxCombo;
  return (
    score.accuracy !== null &&
    score.accuracy >= 90 &&
    score.misses <= 3 &&
    (score.misses > 0 || longCombo)
  );
}

function strongPlay(score: Score): boolean {
  return score.accuracy !== null && score.accuracy >= 94 && (score.fc || isClose(score));
}

function hasKnownMap(score: Score, sample: boolean): boolean {
  return score.status === 'Ready' || (sample && score.status === 'Illustrative sample values');
}

function percentile(values: number[], rank: number): number {
  values.sort((a, b) => a - b);
  return values[Math.floor((values.length - 1) * rank)];
}

// One vote per revision prevents farming a single map from raising the ceiling.
type SkillMaps = Map<string, Map<string, number[]>>;
function recordDifficulty(groups: SkillMaps, group: string, hash: string, stars: number) {
  let maps = groups.get(group);
  if (!maps) {
    maps = new Map();
    groups.set(group, maps);
  }
  const attempts = maps.get(hash);
  if (attempts) attempts.push(stars);
  else maps.set(hash, [stars]);
}
function comfort(maps: Map<string, number[]>) {
  return percentile(
    [...maps.values()].map((attempts) => percentile(attempts, 0.5)),
    0.7,
  );
}
type ScoredAttempt = {
  score: Score;
  date: number;
  exact: string;
  map: string;
  group: string;
};

export function buildRetryReport(scores: readonly Score[], options: RetryOptions): RetryReport {
  const bands = new Map<string, SkillBand>();
  const skillMaps: SkillMaps = new Map(),
    currentMaps: SkillMaps = new Map();
  const currentCutoff = options.now - currentDays * day;
  const recentAttempts = new Map<string, { lastClose: number; struggles: number[] }>();
  const families = new Map<string, ReturnType<typeof skillGroup>>();
  const fcTimes = new Map<string, ScoredAttempt>();
  const savedTargets = new Map<string, ScoredAttempt>();
  const wantedKeys = new Set(options.list.pins.map((pin) => pin.key));
  const requestedIds = new Set(options.list.pins.map((pin) => pin.scoreId));
  const closePlays: ScoredAttempt[] = [];
  const activeCutoff = options.now - recentDays * day;

  if (!options.player || options.mode === '') return { bands: [], suggestions: [], pins: [] };
  for (const score of scores) {
    if (
      score.mode !== Number(options.mode) ||
      !matchesPlayer(score, options.player) ||
      !score.mapHash
    )
      continue;
    const date = Date.parse(score.date);
    if (!Number.isFinite(date) || date > options.now) continue;
    const rawMods = String(score.mods) + '|' + (score.modsJson ?? '');
    let family = families.get(rawMods);
    if (!family) {
      family = skillGroup(score);
      families.set(rawMods, family);
    }
    const exact = attemptKey(score);
    const map = attemptKey(score, true);
    const completionKey = options.list.anyMods ? map : exact;
    const row = { score, date, exact, map, group: family.key };
    if (score.fc && date > (fcTimes.get(completionKey)?.date ?? -Infinity))
      fcTimes.set(completionKey, row);
    if (wantedKeys.has(exact)) {
      const previous = savedTargets.get(exact);
      const requested = requestedIds.has(score.id);
      if (!previous || requested || (!requestedIds.has(previous.score.id) && date > previous.date))
        savedTargets.set(exact, row);
    }
    if (!rated(score)) continue;
    if (!bands.has(family.key))
      bands.set(family.key, { label: family.label, maps: 0, comfortable: null, ceiling: null });
    if (date >= activeCutoff && hasKnownMap(score, options.sample)) {
      if (strongPlay(score)) {
        recordDifficulty(skillMaps, family.key, map, score.stars);
        if (date >= currentCutoff) recordDifficulty(currentMaps, family.key, map, score.stars);
      }
      // Repeated difficult runs on this specific target outweigh an old near miss.
      if (date >= currentCutoff) {
        const recent = recentAttempts.get(exact) ?? {
          lastClose: -Infinity,
          struggles: [] as number[],
        };
        if (isClose(score)) recent.lastClose = Math.max(recent.lastClose, date);
        else if ((score.accuracy != null && score.accuracy < 90) || score.misses > 6)
          recent.struggles.push(date);
        recentAttempts.set(exact, recent);
      }
    }
    if (!score.fc && isClose(score) && hasKnownMap(score, options.sample)) closePlays.push(row);
  }

  for (const [group, band] of bands) {
    const maps = skillMaps.get(group);
    band.maps = maps?.size ?? 0;
    if (maps && maps.size >= minDistinctMaps) {
      const current = currentMaps.get(group);
      band.comfortable = comfort(maps);
      if (current && current.size >= minDistinctMaps)
        band.comfortable = Math.min(band.comfortable, comfort(current));
      band.ceiling = Math.round((band.comfortable + defaultMargin) * 100) / 100;
    }
  }

  const pinnedMaps = new Set([...savedTargets.values()].map((row) => row.map));
  const dismissedMaps = new Set(options.list.dismissed);
  const attemptsByMap = new Map<string, { rows: ScoredAttempt[]; latest: number }>();
  const manual = options.list.maxStars;
  const manualLimit = manual !== null && Number.isFinite(manual) && manual > 0 ? manual : null;
  const struggling = new Set<string>();
  for (const [key, recent] of recentAttempts)
    if (recent.struggles.filter((date) => date > recent.lastClose).length >= 2) struggling.add(key);
  for (const row of closePlays) {
    if (
      struggling.has(row.exact) ||
      pinnedMaps.has(row.map) ||
      dismissedMaps.has(row.map) ||
      fcTimes.has(options.list.anyMods ? row.map : row.exact)
    )
      continue;
    const band = bands.get(row.group)!;
    const ceiling = Math.min(band.ceiling ?? Infinity, manualLimit ?? Infinity);
    if (!Number.isFinite(ceiling) || row.score.stars! > ceiling) continue;
    const entry = attemptsByMap.get(row.map);
    if (entry) {
      entry.rows.push(row);
      entry.latest = Math.max(entry.latest, row.date);
    } else {
      attemptsByMap.set(row.map, { rows: [row], latest: row.date });
    }
  }

  const available: (RetrySuggestion & { rank: number })[] = [];
  for (const { rows, latest } of attemptsByMap.values()) {
    const attempts = new Map<string, number>();
    for (const row of rows) attempts.set(row.exact, (attempts.get(row.exact) ?? 0) + 1);
    let best: (RetrySuggestion & { rank: number }) | undefined;
    for (const { score, date, group, exact } of rows) {
      const band = bands.get(group)!;
      const ceiling = Math.min(band.ceiling ?? Infinity, manualLimit ?? Infinity);
      const repeat = attempts.get(exact)!;
      const freshness = Math.max(0, 1 - (options.now - date) / (365 * day));
      const gain =
        score.fcPp !== null && score.pp !== null
          ? Math.min(Math.max(score.fcPp - score.pp, 0), 40) / 40
          : 0;
      const fit = Math.max(0, 1 - (ceiling - score.stars!) / 1.5);
      const precision = Math.max(0, ((score.accuracy ?? 90) - 90) / 10);
      const combo = score.maxCombo ? Math.min(1, score.combo / score.maxCombo) : 0;
      const rank =
        Math.min(repeat, 4) +
        (3 - score.misses) * 0.75 +
        freshness +
        gain * 0.4 +
        fit +
        precision +
        combo * 0.5;
      if (!best || rank > best.rank || (rank === best.rank && score.id < best.score.id)) {
        best = {
          score,
          attempts: repeat,
          lastPlayed: new Date(latest).toISOString(),
          ceiling,
          manualLimit:
            manualLimit !== null && (band.ceiling === null || manualLimit <= band.ceiling),
          rank,
        };
      }
    }
    if (best) available.push(best);
  }

  return {
    bands: [...bands.values()].sort((a, b) => b.maps - a.maps || a.label.localeCompare(b.label)),
    suggestions: available
      .sort((a, b) => b.rank - a.rank || b.lastPlayed.localeCompare(a.lastPlayed))
      .slice(0, maxSuggestions)
      .map(({ rank: _, ...suggestion }) => suggestion),
    pins: options.list.pins.map((pin) => {
      const target = savedTargets.get(pin.key);
      const completionKey = options.list.anyMods ? target?.map : pin.key;
      const fc = completionKey ? fcTimes.get(completionKey) : undefined;
      return {
        key: pin.key,
        target: target?.score,
        fc: fc && fc.date > Date.parse(pin.date) ? fc.score : undefined,
      };
    }),
  };
}
