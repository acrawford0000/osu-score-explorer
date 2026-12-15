import { resultsFor, type Drill, trends, type Filters, type Score, type TrendPoint } from './model';

export type Query = {
  requestId: number;
  filters: Filters;
  page: number;
  size: number;
  metric: 'stars' | 'pp' | 'accuracy';
  bucket: 'month' | 'year';
  unique: boolean;
  progression: boolean;
  drill?: Drill | null;
};
export type QueryResult = {
  requestId: number;
  total: number;
  ids: string[];
  maps: number;
  fcs: number;
  years: string[];
  points: TrendPoint[];
};
// Keep just the latest filtered order. The array points into worker-owned
// scores, so changing pages doesn't filter, sort or recalculate totals.
export function prepareQuery(scores: Score[], query: Query) {
  const filtered = resultsFor(scores, query.filters, query.drill);
  return {
    filtered,
    total: filtered.length,
    maps: new Set(filtered.map((s) => s.mapHash)).size,
    fcs: filtered.reduce((n, s) => n + Number(s.fc), 0),
    years: [...new Set(filtered.map((s) => s.date.slice(0, 4)))].sort(),
    points:
      query.progression && query.filters.player && query.filters.mode !== ''
        ? trends(filtered, query.metric, query.bucket, query.unique)
        : [],
  };
}

export function queryPage(view: ReturnType<typeof prepareQuery>, query: Query) {
  const { filtered, ...summary } = view;
  const rows = filtered.slice(query.page * query.size, (query.page + 1) * query.size);
  return { ...summary, requestId: query.requestId, ids: rows.map((s) => s.id), rows };
}

export function queryLibrary(scores: Score[], query: Query): QueryResult {
  return queryPage(prepareQuery(scores, query), query);
}
