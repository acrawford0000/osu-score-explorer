import { invoke, convertFileSrc } from '@tauri-apps/api/core';
export const audioTrack = async (id: string) => {
  const path = await invoke<string | null>('audio_track', { id });
  return path ? convertFileSrc(path) : null;
};
import type { Library, GameSource } from './model';
export const saveCsv = (csv: string) => invoke<boolean>('export_scores_csv', { csv });
export const saveSources = (sources: GameSource[]) =>
  invoke<GameSource[]>('save_sources', { sources });
export const isDesktop = '__TAURI_INTERNALS__' in window;
export const loadLibrary = () => invoke<Library>('load_library');
export type ScanProgress = {
  phase: 'idle' | 'running' | 'paused' | 'cancelling' | 'interrupted';
  folder: number;
  folders: number;
  stage: string;
  processed: number;
  total: number;
  workers: number;
};
export type QueueAction = 'pause' | 'resume' | 'cancel';
export const scanLibrary = (sources: GameSource[] | null, force: boolean) =>
  invoke<{ library: Library; completed: number; errors: string[]; cancelled: boolean }>(
    'scan_library',
    { sources, force },
  );
export const discardInterruptedImport = () => invoke<void>('discard_interrupted_import');
export const scanProgress = () => invoke<ScanProgress>('scan_progress');
export const controlImport = (action: QueueAction) => invoke<void>('control_import', { action });
export const controlCalculations = (action: QueueAction) =>
  invoke<void>('control_calculations', { action });
export const prioritizeCalculations = (ids: string[]) =>
  invoke<void>('prioritize_calculations', { ids });
export const startupRetryList = () => invoke<boolean>('startup_retry_list');
export const artwork = (id: string) => invoke<string | null>('artwork', { id });
export const replayAvailability = (ids: string[]) =>
  invoke<{ available: { id: string; filename: string }[]; warning: string | null }>(
    'replay_availability',
    { ids },
  );
export const exportReplay = (id: string, directory: string, online = false) =>
  invoke<string>('export_replay', { id, directory, online });
export type OnlineReplayStatus = {
  id: string;
  state: string;
  message: string;
  retryAfter: number | null;
};
export const connectOnlineReplays = (clientId: string, clientSecret: string) =>
  invoke<ApiConnection>('connect_online_replays', { credentials: { clientId, clientSecret } });
export type ApiConnection = {
  connected: boolean;
  saved: boolean;
  clientId: string;
  message: string;
};
export const disconnectOnlineReplays = () => invoke<ApiConnection>('disconnect_online_replays');
export const restoreApiConnection = () => invoke<ApiConnection>('restore_api_connection');
export const forgetApiConnection = () => invoke<ApiConnection>('forget_api_connection');
export const checkOnlineReplay = (id: string) =>
  invoke<OnlineReplayStatus>('check_online_replay', { id });

export type DownloadOptions =
  | { action: 'resume' }
  | { action: 'new' | 'automatic'; songs: string; player: string | null; playerLabel?: string };
export type DownloadBatch = {
  songs: string;
  player: string | null;
  playerLabel: string | null;
  legacy: boolean;
  resumable: boolean;
};
export type DownloadStatus = {
  batch?: DownloadBatch | null;
  activeDownloads?: number;
  downloadedSets?: number;
  running: boolean;
  phase: string;
  message: string;
  total: number;
  completed: number;
  unavailable: number;
  pending: number;
  bytes: number;
  totalBytes: number | null;
  installedSets: number;
  updates: import('./model').Score[];
  issues: string[];
};
export const startDownloads = (options: DownloadOptions) =>
  invoke<void>('start_downloads', { options });
export const downloadStatus = () => invoke<DownloadStatus>('download_status');
export const pauseDownloads = () => invoke<void>('pause_downloads');
export type CalculationStatus = {
  phase:
    | 'idle'
    | 'preparing'
    | 'running'
    | 'pausing'
    | 'paused'
    | 'cancelling'
    | 'cancelled'
    | 'finished'
    | 'failed';
  workers: number;
  difficultyCalculations: number;
  running: boolean;
  processed: number;
  total: number;
  calculated: number;
  unavailable: number;
  message: string;
  updates: import('./model').Score[];
};
export const calculationStatus = () => invoke<CalculationStatus>('calculation_status');
export const startCalculations = () => invoke<void>('start_calculations');
export const selectCalculator = (calculator: string) =>
  invoke<Library>('select_calculator', { calculator });
export const refreshPlayerIdentity = (id: number) =>
  invoke<{ accounts: import('./model').PlayerAccount[]; assignments: [string, number | null][] }>(
    'refresh_player_identity',
    { id },
  );

export const openApiRegistration = () => invoke<void>('open_osu_api_settings');

export const openScorePage = (link: { scoreId: string; mode: number; legacy: boolean }) =>
  invoke<void>('open_score_page', link);
