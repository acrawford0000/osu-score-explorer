import { attemptKey, comparisonKey, playerKey, scoreMods, type Score } from './model';

export type Metric = 'pp' | 'accuracy';
export type CompareRow = { key: string; a?: Score; b?: Score };
export type ComparePage = {
  rows: CompareRow[];
  total: number;
  page: number;
  shared: number;
  onlyA: number;
  onlyB: number;
};

function dateValue(score: Score): number {
  const parsed = Date.parse(score.date);
  return Number.isFinite(parsed) ? parsed : -Infinity;
}

function newestFirst(a: Score, b: Score): number {
  return dateValue(b) - dateValue(a) || a.id.localeCompare(b.id);
}

function metricValue(value: number | null): number {
  return value !== null && Number.isFinite(value) ? value : -Infinity;
}

function bestFirst(a: Score, b: Score, metric: Metric): number {
  const secondary = metric === 'pp' ? 'accuracy' : 'pp';
  return (
    metricValue(b[metric]) - metricValue(a[metric]) ||
    metricValue(b[secondary]) - metricValue(a[secondary]) ||
    newestFirst(a, b)
  );
}

export function attemptHistory(scores: Score[], current: Score, anyMods: boolean): Score[] {
  if (!current.mapHash) return [current];
  const key = attemptKey(current, anyMods);
  const hash = current.mapHash.toLowerCase();
  const attempts = scores.filter(
    (score) =>
      score.mode === current.mode &&
      score.mapHash.toLowerCase() === hash &&
      attemptKey(score, anyMods) === key,
  );
  return attempts.sort(newestFirst);
}

export function comparisonReferences(attempts: Score[], current: Score) {
  let previous: Score | undefined;
  let bestPP: Score | undefined;
  let bestAccuracy: Score | undefined;
  const played = dateValue(current);
  for (const attempt of attempts) {
    if (attempt.id === current.id) continue;
    const date = dateValue(attempt);
    if (Number.isFinite(date) && date < played && (!previous || newestFirst(attempt, previous) < 0))
      previous = attempt;
    if (metricValue(attempt.pp) !== -Infinity && (!bestPP || bestFirst(attempt, bestPP, 'pp') < 0))
      bestPP = attempt;
    if (
      metricValue(attempt.accuracy) !== -Infinity &&
      (!bestAccuracy || bestFirst(attempt, bestAccuracy, 'accuracy') < 0)
    )
      bestAccuracy = attempt;
  }
  return { previous, bestPP, bestAccuracy };
}

export function groupComparison(scores: Score[], left: string, right: string, mode: string) {
  const groups = new Map<string, CompareRow>();
  if (!left || !right || left === right) return [];
  for (const score of scores) {
    if (!score.mapHash || (mode !== '' && score.mode !== Number(mode))) continue;
    const player = playerKey(score);
    if (player !== left && player !== right) continue;
    const side = player === left ? 'a' : 'b';
    const key = comparisonKey(score);
    let row = groups.get(key);
    if (!row) {
      row = { key };
      groups.set(key, row);
    }
    const best = row[side];
    if (!best || bestFirst(score, best, 'pp') < 0) row[side] = score;
  }
  return [...groups.values()];
}

export function pageComparison(
  rows: CompareRow[],
  options: { search: string; includeUnmatched: boolean; page: number; size: number },
): ComparePage {
  const terms = options.search.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (score?: Score): boolean => {
    if (!score) return false;
    if (!terms.length) return true;
    const text = [score.title, score.artist, score.difficulty, score.mapper, score.mapHash]
      .join(' ')
      .toLowerCase();
    return terms.every((term) => text.includes(term));
  };
  let shared = 0;
  let onlyA = 0;
  let onlyB = 0;
  const included: CompareRow[] = [];
  for (const row of rows) {
    if (!matches(row.a) && !matches(row.b)) continue;
    if (row.a && row.b) shared++;
    else if (row.a) onlyA++;
    else onlyB++;
    if ((row.a && row.b) || options.includeUnmatched) included.push(row);
  }
  const bestPP = (r: CompareRow) =>
    Math.max(metricValue(r.a?.pp ?? null), metricValue(r.b?.pp ?? null));
  included.sort(
    (a, b) =>
      bestPP(b) - bestPP(a) ||
      (a.a || a.b)!.title.localeCompare((b.a || b.b)!.title) ||
      a.key.localeCompare(b.key),
  );
  const page = Math.max(0, Math.min(options.page, Math.ceil(included.length / options.size) - 1));
  return {
    rows: included.slice(page * options.size, (page + 1) * options.size),
    total: included.length,
    page,
    shared,
    onlyA,
    onlyB,
  };
}

export const comparisonModes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];

export function modDescription(score: Score): string {
  const mods = scoreMods(score);
  const gameplay = score.gameplayLazer ? 'lazer gameplay' : 'stable gameplay';
  if (!score.modsJson) return [mods, gameplay].join(' · ');
  try {
    const details = JSON.parse(score.modsJson) as {
      acronym: string;
      settings?: Record<string, unknown>;
    }[];
    const settings = details.flatMap(({ acronym, settings }) =>
      Object.entries(settings ?? {}).flatMap(([key, value]) => {
        if (value == null || !['string', 'number', 'boolean'].includes(typeof value)) return [];
        if (key === 'speed_change') return [`${value}× ${acronym}`];
        return [`${acronym} ${key.replaceAll('_', ' ')} ${String(value)}`];
      }),
    );
    return [mods, gameplay, ...settings].join(' · ');
  } catch {
    return [mods, gameplay].join(' · ');
  }
}

export function scoreDate(score: Score): string {
  return Number.isFinite(dateValue(score)) ? new Date(score.date).toISOString().slice(0, 10) : '—';
}

export function scoreTime(score: Score): string {
  return Number.isFinite(dateValue(score)) ? new Date(score.date).toISOString().slice(11, 19) : '';
}

export function formatMetric(value: number | null, digits: number, unit: string): string {
  if (value === null || !Number.isFinite(value)) return '—';
  return (
    value.toLocaleString(undefined, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }) + unit
  );
}

export function formatDelta(
  current: number | null,
  reference: number | null,
  digits: number,
  unit = '',
): string {
  if (
    current === null ||
    reference === null ||
    !Number.isFinite(current) ||
    !Number.isFinite(reference)
  )
    return '—';
  const rounded = +(current - reference).toFixed(digits);
  return (rounded > 0 ? '+' : '') + formatMetric(rounded || 0, digits, unit);
}
