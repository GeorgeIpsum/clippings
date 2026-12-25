import * as assert from 'node:assert/strict';
import { buildConfiguration, effectiveView, nextExpanded, nextViewStyle, trueKeys, viewStateOf } from '../../config/configuration';
import { usesLanguageIds } from '../../config/sync';
import type { PersistedViewState } from '../../state/viewState';

const empty: PersistedViewState = { currentFilter: '', filtered: false, includeGlobs: [], excludeGlobs: [] };

describe('configuration builder', () => {
  it('keeps only exclude keys whose value is exactly true', () => {
    assert.deepEqual(trueKeys({ '**/.git': true, '**/x': false, '**/y': { when: '$(basename).ts' }, '**/z': 'true' }), [
      '**/.git',
    ]);
    assert.deepEqual(trueKeys(undefined), []);
    assert.deepEqual(trueKeys('nope'), []);
  });

  it('nests the six groups and adds the VS Code settings and view state', () => {
    const settings = buildConfiguration({
      groups: {
        general: { tags: ['TODO'], statusBarClickBehaviour: 'cycle' },
        highlights: { enabled: false },
        filtering: { excludeGlobs: [] },
        tree: { flat: true, buttons: { reveal: true } },
        regex: { regex: '($TAGS)' },
        languages: { customPatterns: [{ extensions: ['just'], lineComments: ['#'] }] },
      },
      contributedLanguages: () => [],
      fileAssociations: () => ({}),
      filesExclude: { '**/.git': true, '**/.DS_Store': false },
      searchExclude: { '**/dist': true },
      explorerCompactFolders: true,
      viewState: { ...empty, flat: false, currentFilter: 'fix', filtered: true, includeGlobs: ['/a/*'] },
    });
    assert.deepEqual(settings.general.tags, ['TODO']);
    assert.equal(settings.highlights.enabled, false);
    assert.equal(settings.tree.flat, true);
    assert.equal(settings.regex.regex, '($TAGS)');
    assert.deepEqual(settings.languages, { customPatterns: [{ extensions: ['just'], lineComments: ['#'] }] });
    assert.deepEqual(settings.languageAssociations, {});
    assert.deepEqual(settings.filesExclude, ['**/.git']);
    assert.deepEqual(settings.searchExclude, ['**/dist']);
    assert.equal(settings.explorerCompactFolders, true);
    assert.deepEqual(settings.viewState, { flat: false, filter: 'fix', includeGlobs: ['/a/*'], excludeGlobs: [] });
    // The object must survive JSON, which is how it reaches the server.
    assert.deepEqual(JSON.parse(JSON.stringify(settings)), settings);
  });

  it('treats a missing group as empty so the server fills defaults', () => {
    const settings = buildConfiguration({
      groups: { general: undefined, highlights: null, filtering: 3, tree: {}, regex: {}, languages: 'nope' },
      contributedLanguages: () => [],
      fileAssociations: () => ({}),
      filesExclude: undefined,
      searchExclude: undefined,
      explorerCompactFolders: 'yes',
      viewState: empty,
    });
    assert.deepEqual(settings.general, {});
    assert.deepEqual(settings.highlights, {});
    assert.deepEqual(settings.filtering, {});
    assert.deepEqual(settings.languages, {});
    assert.deepEqual(settings.languageAssociations, {});
    assert.equal(settings.explorerCompactFolders, false);
  });

  describe('language sources', () => {
    let reads = 0;
    const base = {
      filesExclude: {},
      searchExclude: {},
      explorerCompactFolders: false,
      viewState: empty,
      contributedLanguages: () => {
        reads += 1;
        return [{ id: 'bicep', extensions: ['.bicep'] }];
      },
      fileAssociations: () => {
        reads += 1;
        return { '*.txt': 'bicep' };
      },
    };
    const groups = { general: {}, highlights: {}, filtering: {}, tree: {}, regex: {} };
    const build = (languages: unknown) => buildConfiguration({ ...base, groups: { ...groups, languages } });
    const withoutIds = { customPatterns: [{ extensions: ['x'], lineComments: ['#'] }] };
    const withIds = { customPatterns: [{ languageIds: ['bicep'], lineComments: ['//'] }] };

    it('reads language sources only when a custom pattern names a language id', () => {
      reads = 0;
      const none = build(withoutIds);
      assert.deepEqual(none.languageAssociations, {});
      assert.equal(reads, 0);
      const some = build(withIds);
      assert.equal(reads, 2);
      assert.deepEqual(some.languageAssociations, {
        bicep: { extensions: ['.bicep', '.txt'], filenames: [], filenamePatterns: [] },
      });
      assert.deepEqual(some.languages.customPatterns, [{ languageIds: ['bicep'], lineComments: ['//'] }]);
      assert.deepEqual(build(undefined).languages, {});
      assert.deepEqual(JSON.parse(JSON.stringify(some)), some);
    });

    it('knows when a push depends on installed extensions', () => {
      assert.equal(usesLanguageIds(build(withIds)), true);
      assert.equal(usesLanguageIds(build(withoutIds)), false);
      assert.equal(usesLanguageIds(build(undefined)), false);
      assert.equal(usesLanguageIds(build({ customPatterns: [{ languageIds: [] }, { languageIds: [7] }] })), false);
    });
  });

  it('omits view flags the user never clicked', () => {
    const state = viewStateOf({ ...empty, tagsOnly: true });
    assert.deepEqual(state, { tagsOnly: true, filter: '', includeGlobs: [], excludeGlobs: [] });
    assert.ok(!('flat' in state));
  });

  it('sends the filter only while it is active', () => {
    assert.equal(viewStateOf({ ...empty, currentFilter: 'bug', filtered: false }).filter, '');
    assert.equal(viewStateOf({ ...empty, currentFilter: 'bug', filtered: true }).filter, 'bug');
  });

  it('applies clicked view state over the tree settings', () => {
    const tree = { flat: true, tagsOnly: false, expanded: false, groupedByTag: true, groupedBySubTag: false };
    const view = effectiveView(tree, { flat: false, expanded: true, filter: '', includeGlobs: [], excludeGlobs: [] });
    assert.deepEqual(view, { flat: false, tagsOnly: false, expanded: true, groupedByTag: true, groupedBySubTag: false });
  });
});

describe('next view style', () => {
  const tree = { flat: false, tagsOnly: false };
  const flat = { flat: true, tagsOnly: false };
  const tagsOnly = { flat: false, tagsOnly: true };

  it('steps tree, flat, tags only, tree', () => {
    assert.deepEqual(nextViewStyle(tree), flat);
    assert.deepEqual(nextViewStyle(flat), tagsOnly);
    assert.deepEqual(nextViewStyle(tagsOnly), tree);
  });

  it('treats flat with tags only, which only settings can give, as tags only', () => {
    assert.deepEqual(nextViewStyle({ flat: true, tagsOnly: true }), tree);
  });

  it('returns to the start after three steps', () => {
    for (const start of [tree, flat, tagsOnly]) {
      assert.deepEqual(nextViewStyle(nextViewStyle(nextViewStyle(start))), start);
    }
  });

  // The server rejects such a configuration and renders the defaults, so the
  // step has to start from tree view too.
  it('reads a non-boolean setting as off', () => {
    assert.deepEqual(nextViewStyle({ flat: 'yes', tagsOnly: 'yes' } as never), flat);
    assert.deepEqual(nextViewStyle({ flat: 'yes', tagsOnly: false } as never), flat);
  });
});

describe('next expanded', () => {
  it('flips the flag', () => {
    assert.equal(nextExpanded({ expanded: false }), true);
    assert.equal(nextExpanded({ expanded: true }), false);
  });

  it('reads a non-boolean setting as collapsed', () => {
    assert.equal(nextExpanded({ expanded: 'yes' } as never), true);
  });
});
