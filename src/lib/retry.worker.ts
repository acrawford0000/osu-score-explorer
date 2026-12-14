import type { Score } from './model';
import { buildRetryReport, type RetryOptions, type RetryReport } from './retry';

export type RetryRequest = {
  id: number;
  scores?: Score[];
  changes?: [index: number, score: Score][];
  options: RetryOptions;
};
export type RetryResponse = { id: number; report: RetryReport };

let scores: Score[] = [];
self.onmessage = ({ data }: MessageEvent<RetryRequest>) => {
  if (data.scores) scores = data.scores;
  if (data.changes) for (const [index, score] of data.changes) scores[index] = score;
  const response: RetryResponse = { id: data.id, report: buildRetryReport(scores, data.options) };
  self.postMessage(response);
};
