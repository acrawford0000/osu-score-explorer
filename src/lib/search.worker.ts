/// <reference lib="webworker" />
import { queryLibrary, type Query } from './query';
import { csv } from './exploration';
import { resultsFor, type Filters, type Drill } from './model';
import type { Score } from './model';

let scores: Score[] = [];
let positions = new Map<string, number>();
self.onmessage = (
  event: MessageEvent<
    | { type: 'load' | 'patch'; scores: Score[] }
    | { type: 'query'; query: Query }
    | { type: 'export'; filters: Filters; drill: Drill | null; preferRomanized: boolean }
  >,
) => {
  if (event.data.type === 'export') {
    try {
      const rows = resultsFor(scores, event.data.filters, event.data.drill);
      self.postMessage({
        csv: csv(rows, event.data.preferRomanized),
        count: rows.length,
      });
    } catch (error) {
      self.postMessage({ csv: null, error: String(error) });
    }
  } else if (event.data.type === 'query') self.postMessage(queryLibrary(scores, event.data.query));
  else if (event.data.type === 'load') {
    scores = event.data.scores;
    positions = new Map(scores.map((s, i) => [s.id, i]));
  } else
    for (const score of event.data.scores) {
      const index = positions.get(score.id);
      if (index !== undefined) scores[index] = score;
    }
};
