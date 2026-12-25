// The configuration object the client sends in `initialize` and
// `clippings/configure` (spec 6.3). Pure: the caller reads the settings.

import type { Filtering, General, Highlights, Languages, RegexSettings, Settings, Tree, ViewState } from '../protocol';
import type { PersistedViewState } from '../state/viewState';
import { configuredLanguageIds, languageAssociations, type ContributedLanguage } from './languages';

/** The `clippings.*` groups the server reads, as VS Code resolves them at window level. */
export const GROUPS = ['general', 'highlights', 'filtering', 'tree', 'regex', 'languages'] as const;
export type Group = (typeof GROUPS)[number];

export interface ConfigurationSources {
  /** `getConfiguration('clippings').get(group)` for each group. */
  groups: Record<Group, unknown>;
  /** `files.exclude`, `search.exclude` and `explorer.compactFolders`. */
  filesExclude: unknown;
  searchExclude: unknown;
  explorerCompactFolders: unknown;
  viewState: PersistedViewState;
  /**
   * `contributes.languages` of every installed extension, and
   * `files.associations`. Thunks: neither is read unless a custom pattern
   * names a language id.
   */
  contributedLanguages: () => ContributedLanguage[];
  fileAssociations: () => unknown;
}

/** Keys of a VS Code exclude object whose value is exactly `true`. */
export function trueKeys(value: unknown): string[] {
  if (!value || typeof value !== 'object') return [];
  return Object.entries(value as Record<string, unknown>)
    .filter(([, v]) => v === true)
    .map(([k]) => k);
}

function group<T>(value: unknown): T {
  // JSON boundary: VS Code validated the values against the manifest schema
  // and the server reports anything it cannot read as a warning.
  return (value && typeof value === 'object' ? { ...value } : {}) as T;
}

export function viewStateOf(persisted: PersistedViewState): ViewState {
  const state: ViewState = {
    filter: persisted.filtered ? persisted.currentFilter : '',
    includeGlobs: [...persisted.includeGlobs],
    excludeGlobs: [...persisted.excludeGlobs],
  };
  for (const key of ['flat', 'tagsOnly', 'expanded', 'groupedByTag', 'groupedBySubTag'] as const) {
    const value = persisted[key];
    if (value !== undefined) state[key] = value;
  }
  return state;
}

export function buildConfiguration(src: ConfigurationSources): Settings {
  const languageIds = configuredLanguageIds(src.groups.languages);
  return {
    general: group<General>(src.groups.general),
    highlights: group<Highlights>(src.groups.highlights),
    filtering: group<Filtering>(src.groups.filtering),
    tree: group<Tree>(src.groups.tree),
    regex: group<RegexSettings>(src.groups.regex),
    languages: group<Languages>(src.groups.languages),
    viewState: viewStateOf(src.viewState),
    filesExclude: trueKeys(src.filesExclude),
    searchExclude: trueKeys(src.searchExclude),
    explorerCompactFolders: src.explorerCompactFolders === true,
    languageAssociations:
      languageIds.length === 0 ? {} : languageAssociations(languageIds, src.contributedLanguages(), src.fileAssociations()),
  };
}

/** The effective view options: clicked view state over the `tree.*` settings. */
export interface EffectiveView {
  flat: boolean;
  tagsOnly: boolean;
  expanded: boolean;
  groupedByTag: boolean;
  groupedBySubTag: boolean;
}

export function effectiveView(tree: Pick<Tree, keyof EffectiveView>, state: ViewState): EffectiveView {
  return {
    flat: state.flat ?? tree.flat,
    tagsOnly: state.tagsOnly ?? tree.tagsOnly,
    expanded: state.expanded ?? tree.expanded,
    groupedByTag: state.groupedByTag ?? tree.groupedByTag,
    groupedBySubTag: state.groupedBySubTag ?? tree.groupedBySubTag,
  };
}

/**
 * The view style after `view` in the cycle tree -> flat -> tags only -> tree.
 * `flat && tagsOnly`, which only the settings can give, counts as tags only,
 * because that is what the server renders (it tests `tagsOnly` first). Only
 * `true` counts as on: the server rejects a configuration with a non-boolean
 * here and renders the defaults.
 */
export function nextViewStyle(view: Pick<EffectiveView, 'flat' | 'tagsOnly'>): { flat: boolean; tagsOnly: boolean } {
  if (view.tagsOnly === true) return { flat: false, tagsOnly: false };
  if (view.flat === true) return { flat: false, tagsOnly: true };
  return { flat: true, tagsOnly: false };
}

/**
 * What Toggle Tree Expansion writes to `expanded` from `view`. Only `true`
 * counts as expanded, for the reason `nextViewStyle` gives.
 */
export function nextExpanded(view: Pick<EffectiveView, 'expanded'>): boolean {
  return view.expanded !== true;
}
