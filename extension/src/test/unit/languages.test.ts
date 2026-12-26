import * as assert from 'node:assert/strict';
import { configuredLanguageIds, languageAssociations } from '../../config/languages';

describe('language associations', () => {
  const contributed = [
    { id: 'bicep', extensions: ['.bicep'], filenames: ['bicepconfig'] },
    { id: 'bicep', extensions: ['.bicep', '.bicepparam'], filenamePatterns: ['*.bicep.tmpl'] },
    { id: 'python', extensions: ['.py'] },
    { id: 'odd', extensions: [3, '.odd'] as unknown as string[] },
  ];

  it('collects the configured ids in order, once each', () => {
    assert.deepEqual(
      configuredLanguageIds({
        customPatterns: [{ languageIds: ['bicep', 'odd'] }, { extensions: ['x'] }, { languageIds: ['bicep', 7] }, 'junk'],
      }),
      ['bicep', 'odd'],
    );
    assert.deepEqual(configuredLanguageIds(undefined), []);
    assert.deepEqual(configuredLanguageIds({ customPatterns: 'nope' }), []);
    assert.deepEqual(configuredLanguageIds({ customPatterns: [null, { languageIds: 'bicep' }] }), []);
  });

  it('returns associations for the named ids only', () => {
    assert.deepEqual(languageAssociations(['bicep', 'ghost', 'odd'], contributed, undefined), {
      bicep: { extensions: ['.bicep', '.bicepparam'], filenames: ['bicepconfig'], filenamePatterns: ['*.bicep.tmpl'] },
      ghost: { extensions: [], filenames: [], filenamePatterns: [] },
      odd: { extensions: ['.odd'], filenames: [], filenamePatterns: [] },
    });
  });

  it('sorts files.associations keys into extensions, filenames and patterns', () => {
    const a = languageAssociations(['bicep'], [], {
      '*.txt': 'bicep', 'Deployfile': 'bicep', '**/infra/*.cfg': 'bicep', '*.d.*': 'bicep', '*.py': 'python', 'x': 5,
    });
    assert.deepEqual(a['bicep'], {
      extensions: ['.txt'], filenames: ['Deployfile'], filenamePatterns: ['**/infra/*.cfg', '*.d.*'],
    });
  });

  it('merges files.associations after the contributed entries, without duplicates', () => {
    const a = languageAssociations(['bicep'], contributed, { '*.bicep': 'bicep', '*.txt': 'bicep', 'a/b': 'bicep' });
    assert.deepEqual(a['bicep'], {
      extensions: ['.bicep', '.bicepparam', '.txt'],
      filenames: ['bicepconfig'],
      filenamePatterns: ['*.bicep.tmpl', 'a/b'],
    });
  });

  it('survives contributions and ids that are not what the schema says', () => {
    const junk = [null, 'x', { id: 7 }, { id: 'bicep', extensions: 'nope', filenames: [null, 'f'] }] as never;
    assert.deepEqual(languageAssociations(['bicep', 'constructor'], junk, []), {
      bicep: { extensions: [], filenames: ['f'], filenamePatterns: [] },
      constructor: { extensions: [], filenames: [], filenamePatterns: [] },
    });
  });

  it('returns an empty map for no ids', () => {
    assert.deepEqual(languageAssociations([], contributed, { '*.txt': 'bicep' }), {});
  });
});
