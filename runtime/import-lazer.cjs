// Reads an app-owned immutable snapshot, never the live game database.
const fs = require('node:fs');
const path = require('node:path');
const Realm = require('realm');
const { normalizeStatistics } = require('./statistics.cjs');
const [snapshot, root, output] = process.argv.slice(2);
let realm;
try {
  const version = Realm.schemaVersion(snapshot);
  realm = new Realm({ path: snapshot, readOnly: true, schemaVersion: version });
  const schema = realm.schema.find(s => s.name === 'Score');
  for (const field of ['ID','Date','Ruleset','Statistics','IsLegacyScore','Mods','BeatmapHash']) {
    if (!schema?.properties[field]) throw Error(`Unsupported lazer schema ${version}: missing ${field}`);
  }
  const replayOnly = process.argv[5] === '--replays';
  const bySha = replayOnly ? new Map() : new Map([...realm.objects('Beatmap')].map(m => [m.Hash, m]));
  const filePath = hash => /^[a-f0-9]{64}$/i.test(hash || '') ? path.join(root, 'files', hash[0], hash.slice(0,2), hash) : null;
  const name = value => value?.trim() || null;
  const rows = [];
  // Lazer snapshots can contain both legacy PascalCase and newer API-style snake_case enums.
  for (const s of realm.objects('Score')) {
    if (s.DeletePending) continue;
    if (replayOnly) {
      const replay = [...s.Files].find(f => f.Filename?.toLowerCase().endsWith('.osr'));
      rows.push({ id: `lazer:${s.ID}`, path: filePath(replay?.File?.Hash) });
      continue;
    }
    const m = s.BeatmapInfo && s.BeatmapInfo.Hash === s.BeatmapHash ? s.BeatmapInfo : bySha.get(s.BeatmapHash);
    const metadata = m?.Metadata;
    const background = [...(m?.BeatmapSet?.Files || [])].find(f => f.Filename?.replaceAll('\\','/').toLowerCase() === metadata?.BackgroundFile?.replaceAll('\\','/').toLowerCase());
    rows.push({
      id: s.ID.toString(), legacy: s.IsLegacyScore, legacyId: s.LegacyOnlineID > 0 ? String(s.LegacyOnlineID) : null,
      onlineId: s.OnlineID > 0 ? String(s.OnlineID) : null, playerId: s.User?.OnlineID > 1 ? s.User.OnlineID : null,
      player: s.User?.Username || 'Unknown player', date: s.Date.toISOString(), mode: s.Ruleset?.OnlineID,
      mapHash: m?.MD5Hash || '', mapSha: s.BeatmapHash || '', mapPath: filePath(m?.Hash), artwork: filePath(background?.File?.Hash),
      title: name(metadata?.TitleUnicode) || name(metadata?.Title) || 'Unmatched beatmap',
      artist: name(metadata?.ArtistUnicode) || name(metadata?.Artist) || '',
      titleRomanized: name(metadata?.Title), artistRomanized: name(metadata?.Artist),
      difficulty: m?.DifficultyName || '', mapper: metadata?.Author?.Username || '',
      stats: normalizeStatistics(JSON.parse(s.Statistics || '{}'), s.Ruleset?.OnlineID), maximum: normalizeStatistics(JSON.parse(s.MaximumStatistics || '{}'), s.Ruleset?.OnlineID), mods: JSON.parse(s.Mods || '[]'),
      combo: s.MaxCombo, rawScore: s.TotalScore, legacyScore: s.LegacyTotalScore, accuracy: s.Accuracy * 100,
    });
  }
  const audio = replayOnly ? [...realm.objects('Beatmap')].flatMap(m => {
    const name = m.Metadata?.AudioFile?.replaceAll('\\','/').toLowerCase();
    const file = [...(m.BeatmapSet?.Files || [])].find(f => f.Filename?.replaceAll('\\','/').toLowerCase() === name);
    const stored = filePath(file?.File?.Hash);
    return stored ? [{ hash: m.MD5Hash || m.Hash, path: stored }] : [];
  }) : [];
  const audioByHash = new Map(audio.map(a => [a.hash, a.path]));
  const maps = replayOnly ? [...realm.objects('Beatmap')].flatMap(m => {
    const stored = filePath(m.Hash);
    const name = m.Metadata?.BackgroundFile?.replaceAll('\\','/').toLowerCase();
    const image = [...(m.BeatmapSet?.Files || [])].find(f => f.Filename?.replaceAll('\\','/').toLowerCase() === name);
    return stored ? [{ path: stored, audio: audioByHash.get(m.MD5Hash || m.Hash) || null, background: filePath(image?.File?.Hash) }] : [];
  }) : [];
  fs.writeFileSync(output, JSON.stringify({ schema: version, rows, audio, maps }));
  realm.close();
  process.exit(0);
} catch (e) {
  try { realm?.close(); } catch {}
  console.error(e.message);
  process.exit(1);
}
