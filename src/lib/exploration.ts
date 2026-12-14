import {
  defaultFilters,
  displaySongName,
  scoreMods,
  fcGain,
  type Filters,
  type Score,
} from './model';

export function fullHistory(f: Filters): Filters {
  return {
    ...defaultFilters,
    player: f.player,
    mode: f.mode,
    sort: f.sort,
    ascending: f.ascending,
  };
}

type Adjustment = { label: string; patch: Partial<Filters>; reason?: string };
export function conflicts(f: Filters): Adjustment[] {
  const items: Adjustment[] = [];
  if (!f.includeStable && !f.includeLazer)
    items.push({
      label: 'Include both sources',
      reason: 'Both score sources are off.',
      patch: { includeStable: true, includeLazer: true },
    });
  if (f.maxMisses != null && (f.maxMisses < 1 || ['fc', 'ss', 'comboChoke'].includes(f.preset)))
    items.push({
      label: 'Clear miss limit',
      reason: 'The miss limit requires at least one miss. Zero-miss plays cannot match it.',
      patch: { maxMisses: null },
    });
  if (f.maxNon300 != null && (f.maxNon300 < 1 || f.preset === 'ss'))
    items.push({
      label: 'Clear non-300 limit',
      reason: 'The non-300 limit requires at least one imperfect judgment and excludes SS scores.',
      patch: { maxNon300: null },
    });
  for (const [low, high, name] of [
    ['minStars', 'maxStars', 'stars'],
    ['minPp', 'maxPp', 'PP'],
    ['minAccuracy', 'maxAccuracy', 'accuracy'],
    ['from', 'to', 'dates'],
  ] as const) {
    const a = f[low],
      b = f[high];
    if (a != null && b != null && a !== '' && b !== '' && a > b)
      items.push({
        label: `Swap ${name}`,
        reason: `The ${name} range is reversed.`,
        patch: { [high]: a, [low]: b },
      });
  }
  if (f.modMatch !== 'exclude' && f.mod.match(/.{1,2}/g)?.some((m) => f.excludedMods.includes(m)))
    items.push({
      label: 'Clear exclusions',
      reason: 'A required mod is also excluded.',
      patch: { excludedMods: [] },
    });
  return items;
}
export function criteria(f: Filters, preset: string) {
  const items: Adjustment[] = [];
  function add(label: string, ...keys: (keyof Filters)[]) {
    items.push({ label, patch: Object.fromEntries(keys.map((k) => [k, defaultFilters[k]])) });
  }
  if (f.search) add(`“${f.search}”`, 'search');
  if (f.preset !== 'all') add(preset, 'preset');
  if (!f.includeStable) add('No stable', 'includeStable');
  if (!f.includeLazer) add('No lazer', 'includeLazer');
  if (f.mod) add(`${f.modMatch} ${f.mod}`, 'mod');
  if (f.excludedMods.length) add('Without ' + f.excludedMods.join(', '), 'excludedMods');
  if (f.from) add('From ' + f.from + ' UTC', 'from');
  if (f.to) add('Through ' + f.to + ' UTC', 'to');
  if (f.minStars > 0) add(`≥ ${f.minStars}★`, 'minStars');
  if (f.maxStars != null) add(`≤ ${f.maxStars}★`, 'maxStars');
  if (f.minPp != null) add(`≥ ${f.minPp} PP`, 'minPp');
  if (f.maxPp != null) add(`≤ ${f.maxPp} PP`, 'maxPp');
  if (f.minAccuracy != null) add(`≥ ${f.minAccuracy}%`, 'minAccuracy');
  if (f.maxAccuracy != null) add(`≤ ${f.maxAccuracy}%`, 'maxAccuracy');
  if (f.maxMisses != null) add(`1–${f.maxMisses} misses`, 'maxMisses');
  if (f.maxNon300 != null) add(`1–${f.maxNon300} non-300s`, 'maxNon300');
  if (f.hideCleared)
    add('Hide later FCs · ' + (f.hideCleared === 'same' ? 'same mods' : 'any mods'), 'hideCleared');
  if (f.bestPerMap) add('Best per map · ' + f.sort, 'bestPerMap');
  return items;
}
function csvField(value: unknown) {
  const text = String(value ?? '');
  // Spreadsheet formula injection can come from player-supplied metadata.
  const safe =
    typeof value === 'string' && /^[\s\u0000-\u001f]*[=+\-@]/.test(text) ? "'" + text : text;
  return '"' + safe.replaceAll('"', '""') + '"';
}
export function csv(rows: Score[], preferRomanized = true) {
  const lines = [
    'Player,Player ID,Source,Mode,Artist,Title,Difficulty,Mapper,Map hash,Mods,Mod settings,Gameplay,Stars,Accuracy %,Misses,Combo,FC,PP,PP if FC,Estimated FC PP gain per play,Played UTC,Score ID',
  ];
  for (const s of rows)
    lines.push(
      [
        s.player,
        s.playerId,
        (s.sources?.length ? s.sources : [s.source]).join(' + '),
        ['standard', 'taiko', 'catch', 'mania'][s.mode],
        displaySongName(s.artist, s.artistRomanized, preferRomanized),
        displaySongName(s.title, s.titleRomanized, preferRomanized),
        s.difficulty,
        s.mapper,
        s.mapHash,
        scoreMods(s),
        s.modsJson,
        s.gameplayLazer ? 'lazer' : 'legacy',
        s.stars,
        s.accuracy,
        s.misses,
        s.combo,
        s.fc,
        s.pp,
        s.fcPp,
        fcGain(s)?.toFixed(2),
        s.date,
        s.id,
      ]
        .map(csvField)
        .join(','),
    );
  return '\ufeff' + lines.join('\r\n') + '\r\n';
}
