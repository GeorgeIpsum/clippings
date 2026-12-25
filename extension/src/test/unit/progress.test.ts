import * as assert from 'node:assert/strict';
import { scanProgressMode } from '../../config/clientSettings';
import type { ScanProgressParams, Settings } from '../../protocol';
import { progressMessage, progressSurfaces, progressText } from '../../status/progress';

const p = (filesScanned: number, currentFile: string | null): ScanProgressParams => ({
  generation: 1,
  filesScanned,
  filesWithTodos: 0,
  currentFile,
  elapsedMs: 600,
});

describe('scan progress', () => {
  it('maps each mode to its surfaces', () => {
    assert.deepEqual(progressSurfaces('none'), { statusBar: false, notification: false, tree: false });
    assert.deepEqual(progressSurfaces('status bar'), { statusBar: true, notification: false, tree: false });
    assert.deepEqual(progressSurfaces('notification'), { statusBar: false, notification: true, tree: false });
    assert.deepEqual(progressSurfaces('tree'), { statusBar: false, notification: false, tree: true });
    assert.deepEqual(progressSurfaces('all'), { statusBar: true, notification: true, tree: true });
  });

  it('formats the count with en-US grouping and a singular', () => {
    assert.deepEqual(progressText(p(12345, 'src/a.ts')), { count: '12,345 files', path: 'src/a.ts' });
    assert.deepEqual(progressText(p(1, null)), { count: '1 file', path: null });
    assert.equal(progressText(p(0, null)).count, '0 files');
  });

  it('joins the count and the path, or leaves the path out', () => {
    assert.equal(progressMessage(p(12345, 'src/a.ts')), '12,345 files · src/a.ts');
    assert.equal(progressMessage(p(1, null)), '1 file');
  });

  it('falls back to status bar for an unknown mode', () => {
    const settings = (value: unknown) => ({ general: { showScanningProgress: value } }) as unknown as Settings;
    assert.equal(scanProgressMode(settings('tree')), 'tree');
    for (const bad of ['bogus', undefined, 42, null]) assert.equal(scanProgressMode(settings(bad)), 'status bar');
  });
});
