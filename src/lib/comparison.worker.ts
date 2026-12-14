import { groupComparison, pageComparison, type ComparePage, type CompareRow } from './comparison';
import type { Score } from './model';

export type ComparisonMessage =
  | { type: 'library'; scores: Score[] }
  | {
      type: 'compare';
      id: number;
      left: string;
      right: string;
      mode: string;
      search: string;
      includeUnmatched: boolean;
      page: number;
      size: number;
    };

export type ComparisonReply = { id: number; result: ComparePage };

let scores: Score[] = [];
let grouped: CompareRow[] = [];
let groupedScope: string | null = null;

self.onmessage = ({ data }: MessageEvent<ComparisonMessage>) => {
  if (data.type === 'library') {
    scores = data.scores;
    groupedScope = null;
    return;
  }
  const scope = JSON.stringify([data.left, data.right, data.mode]);
  if (groupedScope !== scope) {
    grouped = groupComparison(scores, data.left, data.right, data.mode);
    groupedScope = scope;
  }
  const reply: ComparisonReply = { id: data.id, result: pageComparison(grouped, data) };
  self.postMessage(reply);
};
