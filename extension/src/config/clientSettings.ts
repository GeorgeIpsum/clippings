// Settings only the client reads. They travel inside the configuration
// object's groups, which the server ignores. Pure.

import type { ScanProgressMode, Settings } from '../protocol';

export interface Buttons {
  reveal: boolean;
  scanMode: boolean;
  viewStyle: boolean;
  groupByTag: boolean;
  groupBySubTag: boolean;
  filter: boolean;
  refresh: boolean;
  expand: boolean;
  export: boolean;
  cycleViewStyle: boolean;
  toggleExpansion: boolean;
}

/**
 * Defaults for `tree.buttons.*`. The first nine are todo-tree's; the last two
 * are Clippings' own buttons, off by default.
 */
export const DEFAULT_BUTTONS: Buttons = {
  reveal: true,
  scanMode: false,
  viewStyle: true,
  groupByTag: true,
  groupBySubTag: false,
  filter: true,
  refresh: true,
  expand: true,
  export: false,
  cycleViewStyle: false,
  toggleExpansion: false,
};

export function buttons(settings: Settings): Buttons {
  const raw = (settings.tree as unknown as { buttons?: Partial<Record<keyof Buttons, unknown>> }).buttons ?? {};
  const out = { ...DEFAULT_BUTTONS };
  for (const key of Object.keys(out) as (keyof Buttons)[]) {
    if (typeof raw[key] === 'boolean') out[key] = raw[key];
  }
  return out;
}

export type ClickBehaviour = 'cycle' | 'reveal' | 'toggle highlights';

export function statusBarClickBehaviour(settings: Settings): ClickBehaviour {
  const value = (settings.general as unknown as { statusBarClickBehaviour?: unknown }).statusBarClickBehaviour;
  return value === 'cycle' || value === 'toggle highlights' ? value : 'reveal';
}

/**
 * Where scan progress shows. The server reads this one too, but only to tell
 * `none` from the rest. Both take anything unknown as `status bar`.
 */
export function scanProgressMode(settings: Settings): ScanProgressMode {
  const value: unknown = settings.general.showScanningProgress;
  switch (value) {
    case 'none':
    case 'notification':
    case 'tree':
    case 'all':
      return value;
    default:
      return 'status bar';
  }
}
