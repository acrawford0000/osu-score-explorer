import { it, describe, expect } from 'vitest';
import {
  defaultFilters as base,
  filterScores,
  resultsFor,
  trends,
  scoreMods,
  modLabel,
  attemptKey,
  gainLabel,
  displaySongName,
  type Score,
} from '../src/lib/model';
import { conflicts, fullHistory, csv } from '../src/lib/exploration';
import { demoScores } from '../src/lib/demo';

const demo = demoScores();
const play = (id: string, fields: Partial<Score> = {}): Score => ({
  ...demo[0],
  playerId: 42,
  id,
  pp: 100,
  date: '2026-01-01T03:30:00Z',
  ...fields,
});

describe('search completeness', () => {
  it('finds either song spelling and exports the selected spelling', () => {
    const row = play('song', {
      title: '夜の歌',
      titleRomanized: 'Yoru no Uta',
      artist: '花',
      artistRomanized: 'Hana',
    });
    for (const search of ['夜の歌', 'yoru no uta', '花 uta', 'hana 夜の歌'])
      expect(filterScores([row], { ...base, search })).toEqual([row]);
    expect(csv([row])).toContain('"Hana","Yoru no Uta"');
    expect(csv([row], false)).toContain('"花","夜の歌"');
    expect(displaySongName('夜の歌', undefined, true)).toBe('夜の歌');
    expect(displaySongName('', 'Hana', false)).toBe('Hana');
  });
  it('reserves No Mod for scores without flags and groups implied stable mods', () => {
    expect(modLabel(0)).toBe('NM');
    for (let bit = 0; bit < 32; bit++) expect(modLabel(2 ** bit)).not.toBe('NM');
    expect(modLabel(32768 | 1048576 | 2097152 | 1073741824)).toBe('4KFIRDMR');
    expect(modLabel(576 | 16416)).toBe('NCPF');
    expect(scoreMods(play('a', { mods: 32768, modsDisplay: 'NM' }))).toBe('4K');
    expect(
      filterScores([play('mania', { mods: 32768, mode: 3 })], { ...base, mode: '3', mod: 'NM' }),
    ).toEqual([]);
  });
  it('keeps exact mod matching by default and combines required and excluded mods on each play', () => {
    expect(filterScores(demo, { ...base, mod: 'HD' })).toHaveLength(19);
    expect(filterScores(demo, { ...base, mod: 'HD', modMatch: 'contains' })).toHaveLength(38);
    expect(
      filterScores(demo, { ...base, mod: 'HD', modMatch: 'contains', excludedMods: ['HR'] }),
    ).toHaveLength(19);
    expect(filterScores(demo, { ...base, mod: 'HD', modMatch: 'exclude' })).toHaveLength(58);
    const rows = [play('hd', { mods: 8 }), play('dt', { mods: 64 }), play('all', { mods: 88 })];
    expect(
      filterScores(rows, { ...base, mod: 'HDDT', modMatch: 'contains' }).map((s) => s.id),
    ).toEqual(['all']);
  });
  it('uses mod settings in comparison even when the displayed acronym is the same', () => {
    const dt = play('a', { modsJson: '[{"acronym":"DT","settings":{"speed_change":1.3}}]' });
    expect(scoreMods(dt)).toBe('DT');
    expect(attemptKey(dt)).not.toBe(attemptKey(play('b', { mods: 64 })));
    expect(attemptKey(dt, true)).toBe(attemptKey(play('b', { mods: 64 }), true));
  });
  it('explains targeted corrections and preserves player, mode and unrelated limits', () => {
    const f = { ...base, player: 'id:42', mode: '3', minPp: 55, preset: 'fc', maxMisses: 2 };
    expect(conflicts(f)).toHaveLength(1);
    expect({ ...f, ...conflicts(f)[0].patch }).toEqual({ ...f, maxMisses: null });
    expect(
      conflicts({
        ...base,
        from: '2026-03-01',
        to: '2026-01-01',
        minStars: 5,
        maxStars: 4,
        includeLazer: false,
        includeStable: false,
      }),
    ).toHaveLength(3);
    expect(conflicts({ ...base, preset: 'fc', maxNon300: 2 })).toHaveLength(0);
    expect(fullHistory(f)).toEqual({ ...base, player: 'id:42', mode: '3' });
  });
  it('sorts oldest first, preserves nulls last, and selects a player’s best before reversing', () => {
    const rows = [
      play('first', { pp: 75, date: '2020-05-01T00:00:00Z' }),
      play('second'),
      play('friend', { playerId: 52, pp: 50 }),
      play('missing', { mapHash: 'other', pp: null }),
    ];
    expect(filterScores(rows, { ...base, ascending: true, sort: 'date' })[0].id).toBe('first');
    expect(
      filterScores(rows, { ...base, ascending: true, bestPerMap: true }).map((s) => s.id),
    ).toEqual(['friend', 'second', 'missing']);
    expect(
      filterScores(rows, { ...base, minPp: 75, maxPp: 100, minAccuracy: 90, maxAccuracy: 100 }),
    ).toHaveLength(2);
    expect(gainLabel(play('gain', { fcPp: 122.5 }))).toBe('+22.5');
  });
  it('looks for later FCs outside the current date range, without leaking another player or mode', () => {
    const target = play('goal');
    const fc = play('fc', { date: '2026-02-04T00:00:00Z', fc: true, misses: 0 });
    const filters = {
      ...base,
      player: 'id:42',
      preset: 'oneMiss',
      to: '2026-01-31',
      hideCleared: 'same' as const,
    };
    const hd = { ...fc, mods: 8 };
    const retained = [
      target,
      hd,
      { ...fc, playerId: 43 },
      { ...fc, mode: 1 },
      { ...fc, date: '2024-01-01T00:00:00Z' },
    ];
    expect(filterScores(retained, filters)).toEqual([target]);
    expect(filterScores(retained, { ...filters, hideCleared: 'any' })).toHaveLength(0);
    expect(filterScores([...retained, fc], filters)).toHaveLength(0);
    expect(filterScores([fc], { ...base, hideCleared: 'same' })).toEqual([fc]);
  });
  it('aligns UTC periods, drill-down and unavailable values including a Chicago New Year boundary', () => {
    const rows = [
      play('best'),
      play('lower', { pp: 50 }),
      play('unknown', { mapHash: 'missing', pp: null }),
      play('prev', { date: '2025-12-31T23:59:59Z' }),
    ];
    const f = { ...base, from: '2026-01-01', to: '2026-01-01' };
    const points = trends(filterScores(rows, f), 'pp', 'month', true);
    expect(points).toEqual([{ period: '2026-01', value: 100, count: 1, missing: 1 }]);
    expect(
      resultsFor(rows, f, { metric: 'pp', unique: true, period: '2026-01' }).map((s) => s.id),
    ).toEqual(['best']);
  });
  it('exports every supplied row with safe spreadsheet text, escaped quotes, sources and gain', () => {
    const result = csv([
      ...demo,
      play('custom', { title: ' =1,"quoted"', sources: ['stable', 'lazer'], fcPp: 123 }),
    ]);
    expect(result.trim().split('\r\n')).toHaveLength(98);
    expect(result).toContain('"stable + lazer"');
    expect(result).toContain('"\' =1,""quoted"""');
    expect(result).toContain('"23.00","2026-01-01T03:30:00Z"');
  });
});
