import { invoke } from '@tauri-apps/api/core';

export type ReplayClient = 'stable' | 'lazer';
export type ReplayDestination = 'default' | ReplayClient;
export type ReplayLaunchers = Record<ReplayClient, string | null> & {
  preferred: ReplayDestination;
};

export const replayTargets: { value: ReplayDestination; label: string }[] = [
  { value: 'default', label: 'System default' },
  { value: 'stable', label: 'osu!stable' },
  { value: 'lazer', label: 'osu!lazer' },
];

export function displayReplayPath(path: string): string {
  return path.replace(/^\\\\\?\\UNC\\/i, '\\\\').replace(/^\\\\\?\\(?=[A-Za-z]:)/, '');
}

export const revealReplay = (path: string) => invoke<void>('reveal_replay', { path });
export const openReplay = (path: string, destination?: ReplayDestination) =>
  invoke<void>('open_replay', { path, destination });
export const getReplayLaunchers = () => invoke<ReplayLaunchers>('get_replay_launchers');
export const chooseReplayLauncher = (client: ReplayClient) =>
  invoke<ReplayLaunchers>('choose_replay_launcher', { client });
export const clearReplayLauncher = (client: ReplayClient) =>
  invoke<ReplayLaunchers>('clear_replay_launcher', { client });
export const setReplayPreference = (destination: ReplayDestination) =>
  invoke<ReplayLaunchers>('set_replay_preference', { destination });
