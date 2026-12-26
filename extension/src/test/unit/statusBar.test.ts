import * as assert from 'node:assert/strict';
import type { ScanProgressParams, StatusParams } from '../../protocol';
import { nextStatusBarMode, OnceNotice, statusBarView } from '../../status/presentation';

const idle: StatusParams = {
  instance: 'i',
  scanning: false,
  interrupted: false,
  needsScan: false,
  error: null,
  warnings: [],
  statusBar: { text: '$(check) 3', tooltip: 'Clippings total', visible: true },
  badge: { value: 0, tooltip: '0 todos' },
  viewTitle: 'Tree',
  hasSubTags: false,
  isEmpty: false,
};

const scanning: StatusParams = { ...idle, scanning: true };
const p = (filesScanned: number, currentFile: string | null): ScanProgressParams => ({
  generation: 1,
  filesScanned,
  filesWithTodos: 0,
  currentFile,
  elapsedMs: 600,
});
const progress = p(12345, 'src/a.ts');

describe('status bar', () => {
  it('shows the server text and clicks through to the click behaviour', () => {
    assert.deepEqual(statusBarView(idle), {
      text: '$(check) 3',
      tooltip: 'Clippings total',
      visible: true,
      command: 'clippings.onStatusBarClicked',
    });
  });

  it('shows scanning, clickable to stop, even when the mode is none', () => {
    const view = statusBarView({ ...idle, scanning: true, statusBar: { text: '', tooltip: '', visible: false } });
    assert.deepEqual(view, {
      text: 'Clippings: Scanning...',
      tooltip: 'Click to interrupt scan',
      command: 'clippings.stopScan',
      visible: true,
    });
  });

  it('shows an interrupted scan, clickable to refresh', () => {
    const view = statusBarView({ ...idle, interrupted: true });
    assert.equal(view.text, 'Clippings: Scanning interrupted.');
    assert.equal(view.command, 'clippings.refresh');
  });

  it('shows the count and the current file while scanning', () => {
    assert.deepEqual(statusBarView(scanning, progress, 'status bar'), {
      text: 'Clippings: Scanning... 12,345 files',
      tooltip: 'Scanning src/a.ts\nClick to interrupt scan',
      command: 'clippings.stopScan',
      visible: true,
    });
    assert.equal(statusBarView(scanning, p(7, null), 'all').tooltip, 'Click to interrupt scan');
  });

  it('keeps today’s text until the first progress message', () => {
    assert.equal(statusBarView(scanning, undefined, 'all').text, 'Clippings: Scanning...');
  });

  it('is not taken over in none, notification and tree', () => {
    for (const mode of ['none', 'notification', 'tree'] as const) {
      assert.deepEqual(statusBarView(scanning, progress, mode), { ...idle.statusBar, command: 'clippings.onStatusBarClicked' });
    }
  });

  it('shows an interrupted scan in every mode and ignores progress when idle', () => {
    assert.equal(statusBarView({ ...idle, interrupted: true }, undefined, 'none').text, 'Clippings: Scanning interrupted.');
    assert.deepEqual(statusBarView(idle, progress, 'all'), statusBarView(idle));
  });

  it('cycles total, tags, top three, current file with todo-tree’s messages', () => {
    const seen: string[] = [];
    let mode = nextStatusBarMode('none');
    seen.push(mode.message);
    for (let i = 0; i < 4; i++) {
      mode = nextStatusBarMode(mode.mode);
      seen.push(`${mode.mode}: ${mode.message}`);
    }
    assert.deepEqual(seen, [
      'Clippings: Now showing total tags',
      'tags: Clippings: Now showing tag counts',
      'top three: Clippings: Now showing top three tag counts',
      'current file: Clippings: Now showing total tags in current file',
      'total: Clippings: Now showing total tags',
    ]);
  });
});

describe('once notices', () => {
  it('shows each distinct set once, in any order', () => {
    const notice = new OnceNotice();
    assert.equal(notice.next([]), undefined);
    assert.equal(notice.next(['b', 'a']), 'Clippings: b; a');
    assert.equal(notice.next(['a', 'b']), undefined);
    assert.equal(notice.next(['a']), 'Clippings: a');
    assert.equal(notice.next([]), undefined);
    assert.equal(notice.next(['a']), 'Clippings: a', 'shown again after it cleared');
  });
});
