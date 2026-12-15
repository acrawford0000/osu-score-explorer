import { ScoreStore, type ScoreRequest, type ScoreReply } from './scoreStore';

const library = new ScoreStore();
self.onmessage = ({ data }: MessageEvent<ScoreRequest>) => {
  const { id, method, args } = data;
  try {
    const value = Reflect.apply(library[method], library, args);
    self.postMessage({ id, value } satisfies ScoreReply);
  } catch (error) {
    self.postMessage({ id, error: String(error) } satisfies ScoreReply);
  }
};
