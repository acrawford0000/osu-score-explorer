import { describe, expect, it } from 'vitest';
import {
  accountIdFromInput,
  distinctNames,
  indexImportedNames,
  previewLink,
  updateLinkedSearches,
} from '../src/lib/accountLinks';
import type { PlayerAccount, Score } from '../src/lib/model';

import { demoScores } from '../src/lib/demo';
import { pinRetry, reassignRetryPins, retryScope } from '../src/lib/retry';

describe('account linking form', () => {
  it('accepts account IDs and osu! profile links with a game mode', () => {
    expect(accountIdFromInput(' 42 ')).toBe(42);
    expect(accountIdFromInput('https://osu.ppy.sh/users/42/mania#scores')).toBe(42);
    expect(accountIdFromInput('1')).toBeNull();
    expect(accountIdFromInput('1e4')).toBeNull();
    expect(accountIdFromInput('9007199254740993')).toBeNull();
    expect(accountIdFromInput('https://example.com/users/42')).toBeNull();
  });

  it('trims and deduplicates aliases without adding the display name to them', () => {
    expect(
      distinctNames([' OLD Name  ', 'old name', 'current name', '', ' Other'], 'Current Name'),
    ).toEqual(['OLD Name', 'Other']);
  });

  it('reports unlinked scores and other currently associated accounts for a name', () => {
    const friend: PlayerAccount = { id: 99, name: 'Current holder', aliases: ['Old name'] };
    const rows = [
      { player: 'Old name', playerId: 99 },
      { player: 'OLD NAME', playerId: 42 },
      { player: ' Old name ' },
      { player: 'old name', playerId: 1 },
      { player: 'unrelated', playerId: 42 },
    ] as Score[];
    const names = indexImportedNames(rows);

    expect(
      previewLink({ id: 42, name: 'Current', aliases: ['old NAME'] }, names, [friend]),
    ).toEqual([
      { name: 'Current', matching: 0, unlinked: 0, linkedHere: 0, otherAccounts: [] },
      { name: 'old NAME', matching: 4, unlinked: 2, linkedHere: 1, otherAccounts: [friend] },
    ]);
  });
});

it('moves pinned notes with exact score IDs and restores them on unlink', () => {
  const row = { ...demoScores()[0], player: 'Old', playerId: undefined };
  const linked = { ...row, playerId: 42 };
  const a = retryScope('name:old', String(row.mode), false);
  const b = retryScope('id:42', String(row.mode), false);
  const initial = pinRetry({}, row, false);
  initial[a].pins[0].note = 'speed practice';
  const updated = reassignRetryPins(initial, [row], [linked]);
  expect(updated[b].pins[0].note).toBe('speed practice');
  expect(updated[a].pins).toHaveLength(0);
  expect(reassignRetryPins(updated, [linked], [row])[a]).toEqual(initial[a]);
  expect(reassignRetryPins(initial, [row], [{ ...linked, id: 'different' }])).toEqual(initial);
  const both = pinRetry(initial, linked, false);
  expect(reassignRetryPins(both, [row], [linked])).toEqual(both);
});

it('moves a saved name search reversibly and leaves shared names and explicit IDs alone', () => {
  const old = { ...demoScores()[0], player: 'Old', playerId: undefined };
  const linked = { ...old, playerId: 42 };
  const other = { ...old, id: 'another', playerId: 71 };
  const original = JSON.stringify([
    { name: 'mine', filters: { player: 'name:old', maxStars: 6 } },
    { name: 'all', filters: { player: 'id:42' } },
  ]);
  let raw = original;
  const store = {
    getItem: () => raw,
    setItem: (_key: string, v: string) => {
      raw = v;
    },
  };
  expect(updateLinkedSearches([old, other], [linked, other], store)).toBe(true);
  expect(raw).toBe(original);
  expect(updateLinkedSearches([old], [linked], store)).toBe(true);
  expect(JSON.parse(raw)[0].filters).toEqual({ player: 'id:42', maxStars: 6 });
  expect(updateLinkedSearches([linked], [old], store)).toBe(true);
  expect(raw).toBe(original);
  raw = 'invalid';
  expect(updateLinkedSearches([old], [linked], store)).toBe(false);
  expect(raw).toBe('invalid');
});
