// Which files the editor associates with the language ids named in
// `clippings.languages.customPatterns`, so the server can resolve a file on
// disk by language id. Pure: the caller reads the editor.

import type { LanguageAssociation } from '../protocol';

/** One `contributes.languages` entry of an installed extension. */
export interface ContributedLanguage {
  id: string;
  extensions?: string[];
  filenames?: string[];
  filenamePatterns?: string[];
}

/** The distinct `languageIds` named in a `clippings.languages` group, in first-seen order. */
export function configuredLanguageIds(languages: unknown): string[] {
  const patterns = (languages as { customPatterns?: unknown } | null | undefined)?.customPatterns;
  if (!Array.isArray(patterns)) return [];
  const ids = new Set<string>();
  for (const pattern of patterns as unknown[]) {
    const named = (pattern as { languageIds?: unknown } | null | undefined)?.languageIds;
    if (!Array.isArray(named)) continue;
    for (const id of named as unknown[]) {
      if (typeof id === 'string') ids.add(id);
    }
  }
  return [...ids];
}

type Field = keyof LanguageAssociation;
const FIELDS: readonly Field[] = ['extensions', 'filenames', 'filenamePatterns'];

/** Characters that make a `files.associations` key more than a plain name. */
const GLOB = /[*?[{/]/;

/** Where a `files.associations` key goes, and as what. */
function classify(key: string): [Field, string] {
  if (key.startsWith('*.') && key.length > 2 && !GLOB.test(key.slice(1))) return ['extensions', key.slice(1)];
  return GLOB.test(key) ? ['filenamePatterns', key] : ['filenames', key];
}

/** Associations for `ids` only: contributed languages merged with `files.associations`. */
export function languageAssociations(
  ids: readonly string[],
  contributed: readonly ContributedLanguage[],
  fileAssociations: unknown,
): Record<string, LanguageAssociation> {
  if (ids.length === 0) return {};
  // Sets drop duplicates and keep first-seen order. A Map, because an id may
  // be any string, `constructor` included.
  const found = new Map<string, Record<Field, Set<string>>>();
  for (const id of ids) found.set(id, { extensions: new Set(), filenames: new Set(), filenamePatterns: new Set() });

  // Extension manifests are not validated against any schema here.
  for (const language of contributed as readonly unknown[]) {
    if (!language || typeof language !== 'object') continue;
    const entry = found.get((language as { id?: unknown }).id as string);
    if (!entry) continue;
    for (const field of FIELDS) {
      const values = (language as Record<Field, unknown>)[field];
      if (!Array.isArray(values)) continue;
      for (const value of values as unknown[]) {
        if (typeof value === 'string') entry[field].add(value);
      }
    }
  }

  if (fileAssociations && typeof fileAssociations === 'object' && !Array.isArray(fileAssociations)) {
    for (const [key, id] of Object.entries(fileAssociations as Record<string, unknown>)) {
      const entry = typeof id === 'string' ? found.get(id) : undefined;
      if (!entry) continue;
      const [field, value] = classify(key);
      entry[field].add(value);
    }
  }

  return Object.fromEntries(
    [...found].map(([id, entry]) => [
      id,
      {
        extensions: [...entry.extensions],
        filenames: [...entry.filenames],
        filenamePatterns: [...entry.filenamePatterns],
      },
    ]),
  );
}
