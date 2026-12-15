import { indexImportedNames, updateLinkedSearches } from './accountLinks';
import {
  attemptHistory,
  comparisonReferences,
  groupComparison,
  pageComparison,
} from './comparison';
import { demoScores } from './demo';
import { csv } from './exploration';
import {
  modNames,
  playerChoices,
  playerKey,
  resultsFor,
  scoreMods,
  type Drill,
  type Filters,
  type Library,
  type PlayerAccount,
  type Score,
} from './model';
import { prepareQuery, queryPage, type Query } from './query';
import { buildRetryReport, reassignRetryPins, type RetryLists, type RetryOptions } from './retry';

export type LibraryInfo = Omit<Library, 'scores'>;
export type ScanResult = {
  library: Library;
  completed: number;
  errors: string[];
  cancelled: boolean;
};
type Relink = { player: string; searches: string | null; lists: RetryLists };
type Identity = { accounts: PlayerAccount[]; assignments: [string, number | null][] };
type Comparison = Parameters<typeof pageComparison>[1] & {
  left: string;
  right: string;
  mode: string;
};

function relinkHistory(before: Score[], after: Score[], state: Relink) {
  let player = state.player;
  if (player && !after.some((s) => playerKey(s) === player)) {
    const ids = new Set(before.filter((s) => playerKey(s) === player).map((s) => s.id));
    const moved = new Set(after.filter((s) => ids.has(s.id)).map(playerKey));
    player = moved.size === 1 ? [...moved][0] : '';
  }
  let searches: string | undefined;
  const saved = updateLinkedSearches(before, after, {
    getItem: () => state.searches,
    setItem: (_, raw) => {
      searches = raw;
    },
  });
  return { player, searches, saved, lists: reassignRetryPins(state.lists, before, after) };
}

// One store per desktop window. All page, history, comparison and retry
// queries run here. The UI receives aggregates and only the requested rows.
export class ScoreStore {
  private scores: Score[] = [];
  private positions = new Map<string, number>();
  private rated = 0;
  private view?: { key: string; result: ReturnType<typeof prepareQuery> };
  private comparison?: { key: string; rows: ReturnType<typeof groupComparison> };

  private invalidate() {
    this.view = undefined;
    this.comparison = undefined;
  }

  private players(accounts?: PlayerAccount[]) {
    return {
      players: playerChoices(this.scores, accounts),
      names: indexImportedNames(this.scores),
    };
  }

  private replace(scores: Score[], accounts?: PlayerAccount[]) {
    this.invalidate();
    this.scores = scores;
    this.positions.clear();
    this.rated = 0;
    const mods = new Set<string>();
    const choices = new Set(['NM']);
    // Parse each distinct mod configuration once while building the menu.
    // Calling modNames on every row would fill the per-score WeakMap on startup.
    const seen = new Set<string>();
    for (const [index, score] of scores.entries()) {
      this.positions.set(score.id, index);
      if (score.stars !== null) this.rated++;
      const key = JSON.stringify([score.mods, score.modsDisplay, score.modsJson]);
      if (seen.has(key)) continue;
      seen.add(key);
      for (const mod of modNames(score)) mods.add(mod);
      choices.add(scoreMods(score));
    }
    return {
      count: scores.length,
      rated: this.rated,
      allMods: [...mods].sort(),
      modChoices: [...new Set([...choices, ...mods])].sort(),
      ...this.players(accounts),
    };
  }

  load(input: ArrayBuffer | Library | ScanResult, links?: Relink) {
    // Only the worker decodes the transferred native response. Plain objects
    // are supported by the in-browser fixture.
    const decoded: Library | ScanResult =
      input instanceof ArrayBuffer ? JSON.parse(new TextDecoder().decode(input)) : input;
    const outcome =
      'library' in decoded
        ? decoded
        : { library: decoded, completed: 0, cancelled: false, errors: [] };
    const { scores, ...library } = outcome.library;
    if (!Array.isArray(scores))
      throw new Error(
        'Could not read the score history. Reopen Score Explorer or rescan your sources.',
      );
    const linked = links && relinkHistory(this.scores, scores, links);
    const summary = this.replace(scores, library.playerAccounts);
    return {
      library,
      summary,
      linked,
      completed: outcome.completed,
      errors: outcome.errors,
      cancelled: outcome.cancelled,
    };
  }

  sample(enabled: boolean) {
    return this.replace(enabled ? demoScores() : []);
  }

  identity(identity: Identity, player: string) {
    const ids = new Map(identity.assignments);
    const aliases = new Map(identity.accounts.map((a) => [a.id, a.aliases]));
    const reassigned = new Set<number | null | undefined>();
    const selected = player.startsWith('id:') ? Number(player.slice(3)) : 0;
    for (const row of this.scores) {
      const previous = row.playerId;
      if (ids.has(row.id)) row.playerId = ids.get(row.id) ?? undefined;
      if (selected && previous === selected) reassigned.add(row.playerId);
      row.playerAliases = row.playerId ? (aliases.get(row.playerId) ?? [row.player]) : [row.player];
    }
    this.invalidate();
    const newId = reassigned.size === 1 ? [...reassigned][0] : undefined;
    return { ...this.players(identity.accounts), player: newId ? 'id:' + newId : player };
  }

  patch(downloaded: Score[], calculated: Score[], calculator: string) {
    const metadata = new Map(downloaded.map((s) => [s.id, s]));
    const patches = new Map([...downloaded, ...calculated].map((s) => [s.id, s]));
    let changed = false;
    for (const [id, patch] of patches) {
      const index = this.positions.get(id);
      if (index === undefined) continue;
      const s = this.scores[index];
      const sameEngine =
        !patch.calculationVersion ||
        patch.calculationVersion.startsWith('lazer-2026') === (calculator === 'lazer');
      const map = metadata.get(id) ?? s;
      const updated = {
        ...s,
        ...(sameEngine ? patch : {}),
        title: map.title,
        artist: map.artist,
        difficulty: map.difficulty,
        mapper: map.mapper,
        titleRomanized: map.titleRomanized ?? s.titleRomanized,
        artistRomanized: map.artistRomanized ?? s.artistRomanized,
        hasArtwork: map.hasArtwork,
        sources: s.sources,
        playerAliases: s.playerAliases,
        playerId: s.playerId,
      };
      this.rated += Number(updated.stars !== null) - Number(s.stars !== null);
      this.scores[index] = updated;
      changed = true;
    }
    if (changed) this.invalidate();
    return { changed, rated: this.rated };
  }

  query(query: Query) {
    const key = JSON.stringify([
      query.filters,
      query.drill,
      query.progression,
      query.metric,
      query.bucket,
      query.unique,
    ]);
    if (this.view?.key !== key) this.view = { key, result: prepareQuery(this.scores, query) };
    return queryPage(this.view.result, query);
  }

  lookup(ids: string[]) {
    return ids.flatMap((id) => {
      const index = this.positions.get(id);
      return index === undefined ? [] : [this.scores[index]];
    });
  }

  attempts(id: string, anyMods: boolean, page: number, size: number, chosen?: string) {
    const [current] = this.lookup([id]);
    if (!current) throw Error('This score is no longer in the library.');
    const rows = attemptHistory(this.scores, current, anyMods);
    const references = comparisonReferences(rows, current);
    const other = rows.find((s) => s.id !== id);
    const selected = chosen && chosen !== id ? rows.find((s) => s.id === chosen) : undefined;
    const reference =
      selected ?? references.previous ?? references.bestPP ?? references.bestAccuracy ?? other;
    const last = Math.max(0, Math.ceil(rows.length / size) - 1);
    const start = Math.min(page, last) * size;
    return { references, reference, total: rows.length, rows: rows.slice(start, start + size) };
  }

  compare(query: Comparison) {
    const key = JSON.stringify([query.left, query.right, query.mode]);
    if (this.comparison?.key !== key)
      this.comparison = {
        key,
        rows: groupComparison(this.scores, query.left, query.right, query.mode),
      };
    return pageComparison(this.comparison.rows, query);
  }

  clearComparison() {
    this.comparison = undefined;
  }

  retry(options: RetryOptions) {
    return buildRetryReport(this.scores, options);
  }

  export(filters: Filters, drill: Drill | null, romanized: boolean) {
    const rows = resultsFor(this.scores, filters, drill);
    return { csv: csv(rows, romanized), count: rows.length };
  }
}

export type LibrarySummary = ReturnType<ScoreStore['sample']>;
export type ScoreMethod = keyof ScoreStore;
export type ScoreRequest = {
  [K in ScoreMethod]: { id: number; method: K; args: Parameters<ScoreStore[K]> };
}[ScoreMethod];
export type ScoreReply = { id: number; value: unknown } | { id: number; error: string };
