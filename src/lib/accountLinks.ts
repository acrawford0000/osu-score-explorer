import { invoke } from '@tauri-apps/api/core';
import { playerKey, type Library, type PlayerAccount, type Score } from './model';

export const listManualLinks = () => invoke<PlayerAccount[]>('list_player_account_links');
export const saveManualLink = (account: PlayerAccount) =>
  invoke<Library>('save_player_account', { account });
export const removeManualLink = (id: number) =>
  invoke<Library>('remove_player_account_link', { id });

const normalizeName = (name: string) => name.trim().toLowerCase();

export function accountIdFromInput(value: string): number | null {
  const idText =
    /^https:\/\/osu\.ppy\.sh\/users\/(\d+)(?:[/?#].*)?$/i.exec(value.trim())?.[1] ?? value.trim();
  if (!/^\d+$/.test(idText)) return null;
  const id = Number(idText);
  return Number.isSafeInteger(id) && id > 1 ? id : null;
}

export function distinctNames(names: string[], currentName = ''): string[] {
  const seen = new Set(['', normalizeName(currentName)]);
  return names
    .map((name) => name.trim())
    .filter((name) => {
      const key = normalizeName(name);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}

interface ImportedName {
  name: string;
  count: number;
  unlinked: number;
  byAccount: ReadonlyMap<number, number>;
}

export function indexImportedNames(scores: readonly Score[]): Map<string, ImportedName> {
  const names = new Map<string, ImportedName & { byAccount: Map<number, number> }>();
  for (const score of scores) {
    const key = normalizeName(score.player);
    let row = names.get(key);
    if (!row) {
      row = { name: score.player.trim(), count: 0, unlinked: 0, byAccount: new Map() };
      names.set(key, row);
    }
    row.count++;
    if (score.playerId && score.playerId > 1) {
      row.byAccount.set(score.playerId, (row.byAccount.get(score.playerId) ?? 0) + 1);
    } else {
      row.unlinked++;
    }
  }
  return names;
}

export function previewLink(
  account: PlayerAccount,
  names: ReadonlyMap<string, ImportedName>,
  accounts: readonly PlayerAccount[],
) {
  return distinctNames([account.name, ...account.aliases]).map((name) => {
    const key = normalizeName(name);
    const matching = names.get(key);
    const otherAccounts = accounts.filter(
      (other) =>
        other.id !== account.id &&
        [other.name, ...other.aliases].some((v) => normalizeName(v) === key),
    );
    return {
      name,
      matching: matching?.count ?? 0,
      unlinked: matching?.unlinked ?? 0,
      linkedHere: matching?.byAccount.get(account.id) ?? 0,
      otherAccounts,
    };
  });
}

// A saved username follows a manual link only when all its existing scores
// resolve to one ID. Preserve its origin to reverse that move on unlink.
export function updateLinkedSearches(
  before: Score[],
  after: Score[],
  storage: Pick<Storage, 'getItem' | 'setItem'>,
): boolean {
  try {
    const raw = storage.getItem('sx-searches');
    if (!raw) return true;
    const searches = JSON.parse(raw);
    if (!Array.isArray(searches)) return false;
    const targets = new Map<string, Set<string>>();
    for (const entry of searches) {
      const source = entry?.linkedFrom ?? entry?.filters?.player;
      if (typeof source === 'string' && source.startsWith('name:')) targets.set(source, new Set());
    }
    if (!targets.size) return true;
    const newKeys = new Map(after.map((s) => [s.id, playerKey(s)]));
    const affected = new Set<string>();
    for (const score of before) {
      const name = 'name:' + score.player.trim().toLowerCase();
      const next = newKeys.get(score.id) ?? name;
      targets.get(name)?.add(next);
      if (playerKey(score) !== next) affected.add(name);
    }
    let changed = false;
    for (const entry of searches) {
      const source = entry?.linkedFrom ?? entry?.filters?.player;
      const candidates = targets.get(source);
      if (!candidates || !affected.has(source) || !entry?.filters) continue;
      const only = candidates.size === 1 ? [...candidates][0] : source;
      const next = only.startsWith('id:') ? only : source;
      if (entry.filters.player === next) continue;
      if (entry.linkedFrom && next !== source) {
        // Never silently redirect an existing account search to another ID.
        entry.filters.player = source;
        delete entry.linkedFrom;
      } else {
        entry.filters.player = next;
        if (next === source) delete entry.linkedFrom;
        else entry.linkedFrom = source;
      }
      changed = true;
    }
    if (changed) storage.setItem('sx-searches', JSON.stringify(searches));
    return true;
  } catch {
    return false;
  }
}
