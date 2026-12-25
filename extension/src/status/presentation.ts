// What the status bar item shows for a server status, the status bar cycle,
// and one-time configuration notices (spec 5.14, 7.7). Pure.

import type { ScanProgressMode, ScanProgressParams, StatusBarMode, StatusParams } from '../protocol';
import { progressSurfaces, progressText } from './progress';

export interface StatusBarView {
  text: string;
  tooltip: string;
  command: string;
  visible: boolean;
}

/** A running scan takes the item over only when `mode` puts progress in the status bar. */
export function statusBarView(
  status: StatusParams,
  progress?: ScanProgressParams,
  mode: ScanProgressMode = 'status bar',
): StatusBarView {
  if (status.scanning && progressSurfaces(mode).statusBar) {
    const { count, path } = progress ? progressText(progress) : { count: null, path: null };
    return {
      text: count === null ? 'Clippings: Scanning...' : `Clippings: Scanning... ${count}`,
      tooltip: path === null ? 'Click to interrupt scan' : `Scanning ${path}\nClick to interrupt scan`,
      command: 'clippings.stopScan',
      visible: true,
    };
  }
  if (status.interrupted) {
    return { text: 'Clippings: Scanning interrupted.', tooltip: 'Click to restart', command: 'clippings.refresh', visible: true };
  }
  return { ...status.statusBar, command: 'clippings.onStatusBarClicked' };
}

/** The `cycle` click: total, tags, top three, current file, total. */
export function nextStatusBarMode(current: StatusBarMode): { mode: StatusBarMode; message: string } {
  switch (current) {
    case 'total':
      return { mode: 'tags', message: 'Clippings: Now showing tag counts' };
    case 'tags':
      return { mode: 'top three', message: 'Clippings: Now showing top three tag counts' };
    case 'top three':
      return { mode: 'current file', message: 'Clippings: Now showing total tags in current file' };
    default:
      return { mode: 'total', message: 'Clippings: Now showing total tags' };
  }
}

/** Remembers the last notice shown, so each distinct one is shown once. */
export class OnceNotice {
  private last = '';

  /** The notice to show for `items`, or undefined when there is none or it was just shown. */
  next(items: readonly string[]): string | undefined {
    const key = [...items].sort().join('\n');
    if (key === this.last) return undefined;
    this.last = key;
    return items.length > 0 ? `Clippings: ${items.join('; ')}` : undefined;
  }
}
