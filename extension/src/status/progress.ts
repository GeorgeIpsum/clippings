// Where the progress of a full scan shows and what it says. Pure.

import type { ScanProgressMode, ScanProgressParams } from '../protocol';

/** A scan shorter than this never opens a notification. */
export const NOTIFICATION_DELAY_MS = 500;

export interface ProgressSurfaces {
  statusBar: boolean;
  notification: boolean;
  tree: boolean;
}

export function progressSurfaces(mode: ScanProgressMode): ProgressSurfaces {
  const all = mode === 'all';
  return {
    statusBar: all || mode === 'status bar',
    notification: all || mode === 'notification',
    tree: all || mode === 'tree',
  };
}

export interface ProgressText {
  /** `12,345 files` or `1 file`. */
  count: string;
  path: string | null;
}

export function progressText(p: ScanProgressParams): ProgressText {
  const noun = p.filesScanned === 1 ? 'file' : 'files';
  return { count: `${p.filesScanned.toLocaleString('en-US')} ${noun}`, path: p.currentFile };
}

/** `N files · PATH`, or `N files` while no file is known. */
export function progressMessage(p: ScanProgressParams): string {
  const { count, path } = progressText(p);
  return path === null ? count : `${count} · ${path}`;
}
