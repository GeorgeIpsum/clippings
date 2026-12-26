import * as assert from 'node:assert/strict';
import * as vscode from 'vscode';
import type { ScanProgressParams } from '../../protocol';
import type { ClippingsApi } from '../../testApi';
import { DEFAULT_TREE } from './fixture';
import { getApi, setSetting, treeBecomes, waitFor, whenIdle } from './helpers';

function inspect(key: string) {
  return vscode.workspace.getConfiguration('clippings').inspect(key);
}

describe('status bar, badge and title', () => {
  let api: ClippingsApi;
  const bar = () => api.test.statusBar();
  const badge = () => api.test.tree.view.badge;

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await treeBecomes(api, DEFAULT_TREE);
  });

  it('is hidden in the default none mode and shows scanning during a scan', async () => {
    assert.equal(bar()?.visible, false);
    const scanning = waitFor('a scanning status bar', () => (bar()?.text === 'Clippings: Scanning...' ? bar() : undefined), [
      api.test.server.onStatus,
    ]);
    await vscode.commands.executeCommand('clippings.refresh');
    const shown = await scanning;
    assert.equal(shown.command, 'clippings.stopScan');
    assert.equal(shown.visible, true);
    await whenIdle(api);
    assert.equal(bar()?.visible, false);
  });

  it('shows the total and tag counts', async () => {
    await setSetting('general.statusBar', 'total');
    await waitFor('the total', () => bar()?.text === '$(check) 8', [api.test.server.onStatus]);
    assert.equal(bar()?.tooltip, 'Clippings total');
    assert.equal(bar()?.command, 'clippings.onStatusBarClicked');
    await setSetting('general.statusBar', 'tags');
    await waitFor(
      'tag counts',
      // todo-tree's spacing: each item ends in a space and items are joined with another.
      () => bar()?.text === '$(check) BUG: 1  HACK: 1  FIXME: 1  TODO: 3  [ ]: 1  [x]: 1',
      [api.test.server.onStatus],
    );
    await setSetting('general.statusBar', undefined);
  });

  it('cycles the mode where it is set, with an information message', async () => {
    await setSetting('general.statusBarClickBehaviour', 'cycle');
    await setSetting('general.statusBar', 'total', vscode.ConfigurationTarget.Workspace);
    try {
      await vscode.commands.executeCommand('clippings.onStatusBarClicked');
      assert.equal(inspect('general.statusBar')?.workspaceValue, 'tags');
      assert.deepEqual(api.test.prompts.shown.at(-1), {
        kind: 'info',
        message: 'Clippings: Now showing tag counts',
        actions: [],
      });
      await vscode.commands.executeCommand('clippings.onStatusBarClicked');
      assert.equal(inspect('general.statusBar')?.workspaceValue, 'top three');
    } finally {
      await setSetting('general.statusBar', undefined, vscode.ConfigurationTarget.Workspace);
      await setSetting('general.statusBarClickBehaviour', undefined);
    }
  });

  it('toggles highlights on click', async () => {
    await setSetting('general.statusBarClickBehaviour', 'toggle highlights');
    try {
      await vscode.commands.executeCommand('clippings.onStatusBarClicked');
      assert.equal(inspect('highlights.enabled')?.globalValue, false);
      await vscode.commands.executeCommand('clippings.onStatusBarClicked');
      assert.equal(inspect('highlights.enabled')?.globalValue, true);
    } finally {
      await setSetting('highlights.enabled', undefined);
      await setSetting('general.statusBarClickBehaviour', undefined);
    }
  });

  it('reveals the view on click', async () => {
    await vscode.commands.executeCommand('workbench.view.explorer');
    await waitFor('a hidden view', () => !api.test.tree.view.visible, [api.test.tree.view.onDidChangeVisibility]);
    await vscode.commands.executeCommand('clippings.onStatusBarClicked');
    await waitFor('a visible view', () => api.test.tree.view.visible, [api.test.tree.view.onDidChangeVisibility]);
  });

  it('sets the badge and the view title', async () => {
    assert.equal(api.test.tree.view.title, 'Tree');
    assert.equal(badge(), undefined);
    await setSetting('general.showActivityBarBadge', true);
    await setSetting('tree.showCountsInTree', true);
    try {
      await waitFor('a badge', () => badge()?.value === 8, [api.test.server.onStatus]);
      assert.equal(badge()?.tooltip, '8 todos');
      await waitFor('a counted title', () => api.test.tree.view.title === 'Tree (8)', [api.test.server.onStatus]);
    } finally {
      await setSetting('general.showActivityBarBadge', undefined);
      await setSetting('tree.showCountsInTree', undefined);
    }
    await waitFor('no badge', () => badge() === undefined, [api.test.server.onStatus]);
  });

  it('shows each distinct configuration warning once', async () => {
    const warnings = () =>
      api.test.prompts.shown.filter((s) => (s.kind === 'warning' ? s.message.includes('notacolour') : false));
    await setSetting('highlights.customHighlight', { TODO: { foreground: 'notacolour' } });
    try {
      await waitFor('a colour warning', () => warnings().length === 1, [api.test.server.onStatus]);
      assert.deepEqual(warnings()[0], {
        kind: 'warning',
        message: 'Clippings: Invalid colour settings: customHighlight.TODO.foreground (notacolour)',
        actions: [],
      });
      await setSetting('tree.showCountsInTree', true);
      await waitFor('another status', () => api.test.tree.view.title === 'Tree (8)', [api.test.server.onStatus]);
      assert.equal(warnings().length, 1);
    } finally {
      await setSetting('tree.showCountsInTree', undefined);
      await setSetting('highlights.customHighlight', undefined);
    }
  });

  it('shows a regex error with an Open Settings action and keeps the last tree', async () => {
    api.test.prompts.script(undefined);
    await setSetting('regex.regex', '(unclosed');
    try {
      const shown = await waitFor(
        'an error',
        () => api.test.prompts.shown.find((s) => (s.kind === 'warning' ? s.message.includes('(unclosed') : false)),
        [api.test.server.onStatus],
      );
      assert.deepEqual(shown.kind === 'warning' && shown.actions, ['Open Settings']);
      assert.ok(api.test.server.status()?.error);
      await treeBecomes(api, DEFAULT_TREE);
    } finally {
      await setSetting('regex.regex', undefined);
    }
    await waitFor('no error', () => api.test.server.status()?.error === null, [api.test.server.onStatus]);
  });
});

describe('scan progress surfaces', () => {
  let api: ClippingsApi;
  const p: ScanProgressParams = {
    generation: 1,
    filesScanned: 12345,
    filesWithTodos: 3,
    currentFile: 'src/app.ts',
    elapsedMs: 600,
  };
  const bar = () => api.test.statusBar();
  const shown = () => api.test.scanProgress();
  const surfaces = () => [shown().progress, shown().notification, api.test.tree.view.message];
  const reset = async () => {
    api.test.injectScanProgress(undefined);
    await setSetting('general.showScanningProgress', undefined);
  };

  // The fixture scan ends before the first 100 ms tick, so these cases inject
  // the scan and its progress. No real status may arrive meanwhile.
  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await treeBecomes(api, DEFAULT_TREE);
  });

  it('shows progress in the status bar by default', async () => {
    try {
      api.test.injectScanProgress(p);
      assert.deepEqual(bar(), {
        text: 'Clippings: Scanning... 12,345 files',
        tooltip: 'Scanning src/app.ts\nClick to interrupt scan',
        command: 'clippings.stopScan',
        visible: true,
      });
      assert.equal(shown().viewMessage, undefined);
      assert.equal(shown().notification, false);
    } finally {
      await reset();
    }
  });

  it('shows a notification only once the scan has run for 500 ms', async () => {
    try {
      await setSetting('general.showScanningProgress', 'notification');
      api.test.injectScanProgress({ ...p, elapsedMs: 400 });
      assert.equal(shown().notification, false);
      api.test.injectScanProgress(p);
      assert.equal(shown().notification, true);
      assert.equal(bar()?.visible, false, 'the status bar is not taken over');
      api.test.injectScanProgress({ ...p, generation: 2, filesScanned: 1, elapsedMs: 100 });
      assert.equal(shown().notification, true, 'a scan that replaces a running one keeps the toast');
    } finally {
      await reset();
    }
  });

  it('opens the notification on its own when progress stops before 500 ms', async () => {
    const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
    try {
      await setSetting('general.showScanningProgress', 'notification');
      // The walk is stuck on one file: no more progress comes to open the toast.
      const start = performance.now();
      api.test.injectScanProgress({ ...p, elapsedMs: 400 });
      assert.equal(shown().notification, false);
      while (!shown().notification && performance.now() - start < 5000) await sleep(10);
      assert.equal(shown().notification, true);
      // Timers may fire a fraction of a millisecond early.
      assert.ok(performance.now() - start >= 95, 'not before the scan has run for 500 ms');
      api.test.injectScanProgress(undefined);
      // A scan that ends before the delay never opens one.
      api.test.injectScanProgress({ ...p, generation: 2, elapsedMs: 400 });
      api.test.injectScanProgress(undefined);
      await sleep(300);
      assert.equal(shown().notification, false, 'the timer does not outlive its scan');
      // Nor does a mode without the notification.
      api.test.injectScanProgress({ ...p, generation: 3, elapsedMs: 400 });
      await setSetting('general.showScanningProgress', 'none');
      await sleep(300);
      assert.equal(shown().notification, false, 'the timer does not outlive the mode');
    } finally {
      await reset();
    }
  });

  it('shows progress in the view message', async () => {
    try {
      await setSetting('general.showScanningProgress', 'tree');
      api.test.injectScanProgress(p);
      assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts');
      assert.equal(bar()?.visible, false);
      assert.equal(shown().notification, false);
    } finally {
      await reset();
    }
  });

  it('updates the view message at most every 300 ms, and the other surfaces every time', async () => {
    const at = (elapsedMs: number, generation = 1) =>
      api.test.deliverScanProgress({ ...p, generation, filesScanned: elapsedMs, elapsedMs });
    const message = () => api.test.tree.view.message;
    const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
    try {
      await setSetting('general.showScanningProgress', 'all');
      const start = performance.now();
      api.test.injectScanProgress({ ...p, filesScanned: 600 });
      const first = 'Scanning... 600 files · src/app.ts';
      assert.equal(message(), first);
      at(700);
      at(800);
      assert.equal(message(), first, 'held back');
      assert.equal(bar()?.text, 'Clippings: Scanning... 800 files');
      // The walk is stuck on one file: no more progress comes to show the last one.
      while (message() === first && performance.now() - start < 5000) await sleep(10);
      assert.equal(message(), 'Scanning... 800 files · src/app.ts', 'the held back progress shows on its own');
      assert.ok(performance.now() - start >= 300, 'not before the gap has passed');
      at(100, 2);
      assert.equal(message(), 'Scanning... 100 files · src/app.ts', 'a new scan shows at once');
      await setSetting('general.showScanningProgress', 'none');
      assert.equal(message(), undefined);
      at(200, 2);
      await setSetting('general.showScanningProgress', 'tree');
      assert.equal(message(), 'Scanning... 200 files · src/app.ts', 'a mode switch shows at once');
      at(300, 2);
      api.test.injectScanProgress(undefined);
      assert.equal(message(), undefined);
      await sleep(400);
      assert.equal(message(), undefined, 'held back progress does not outlive its scan');
    } finally {
      await reset();
    }
  });

  // VS Code debounces a tree view's refreshes and messages together (200 ms,
  // restarted by each), so a message set on every progress holds refreshes
  // back until the scan ends.
  for (const mode of ['status bar', 'tree']) {
    it(`lets the tree refresh while progress keeps arriving in ${mode} mode`, async () => {
      const perf = api.test.tree.perf;
      let ticks: NodeJS.Timeout | undefined;
      try {
        await setSetting('general.showScanningProgress', mode);
        await vscode.commands.executeCommand('clippings-view.focus');
        await waitFor('a visible view', () => api.test.tree.view.visible, [api.test.tree.view.onDidChangeVisibility]);
        const start = performance.now();
        let delivered = 0;
        api.test.injectScanProgress({ ...p, elapsedMs: 0 });
        const stopped = new Promise<void>((resolve) => {
          ticks = setInterval(() => {
            const elapsedMs = performance.now() - start;
            api.test.deliverScanProgress({ ...p, filesScanned: ++delivered, elapsedMs });
            if (elapsedMs >= 3000) {
              clearInterval(ticks);
              resolve();
            }
          }, 100);
        });
        let refreshed = false;
        // Well into the scan, past any refresh from before it.
        const requested = new Promise((resolve) => setTimeout(resolve, 1000)).then(async () => {
          perf.reset();
          // Not through the server, whose status would end the injected scan.
          api.test.tree.refresh();
          await perf.whenItems(1);
          refreshed = true;
        });
        await stopped;
        assert.equal(shown().progress?.filesScanned, delivered, 'every progress was applied');
        assert.equal(refreshed, true, 'the tree refreshed before the progress stopped');
        await requested;
      } finally {
        clearInterval(ticks);
        await reset();
      }
    });
  }

  it('shows all three, and nothing in none', async () => {
    try {
      await setSetting('general.showScanningProgress', 'all');
      api.test.injectScanProgress(p);
      assert.equal(bar()?.text, 'Clippings: Scanning... 12,345 files');
      assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts');
      assert.equal(shown().notification, true);
      await setSetting('general.showScanningProgress', 'none');
      assert.equal(bar()?.visible, false);
      assert.equal(api.test.tree.view.message, undefined);
      assert.equal(shown().notification, false);
      await setSetting('general.showScanningProgress', 'tree');
      assert.equal(api.test.tree.view.message, 'Scanning... 12,345 files · src/app.ts', 're-rendered from the held progress');
    } finally {
      await reset();
    }
  });

  it('clears every surface when the scan ends', async () => {
    try {
      await setSetting('general.showScanningProgress', 'all');
      api.test.injectScanProgress(p);
      api.test.injectScanProgress(undefined);
      assert.equal(bar()?.visible, false);
      assert.equal(api.test.tree.view.message, undefined);
      assert.deepEqual([shown().progress, shown().notification], [undefined, false]);
    } finally {
      await reset();
    }
  });

  it('drops progress that arrives while no scan is running', async () => {
    try {
      await setSetting('general.showScanningProgress', 'all');
      // The server is idle, so this is a message that outlived its scan.
      api.test.deliverScanProgress(p);
      assert.equal(shown().progress, undefined);
      assert.equal(api.test.tree.view.message, undefined);
    } finally {
      await reset();
    }
  });

  it('drops progress from an older scan generation', async () => {
    try {
      api.test.injectScanProgress({ ...p, generation: 5 });
      api.test.deliverScanProgress({ ...p, generation: 4, filesScanned: 1 });
      assert.equal(shown().progress?.filesScanned, 12345);
    } finally {
      await reset();
    }
  });

  it('keeps a cancelled notification closed until the scan ends', async () => {
    try {
      await setSetting('general.showScanningProgress', 'notification');
      api.test.injectScanProgress(p);
      assert.equal(shown().notification, true);
      api.test.cancelScanNotification();
      assert.equal(shown().notification, false);
      // The walk has not noticed the stop yet, so progress keeps coming.
      api.test.deliverScanProgress({ ...p, filesScanned: 12400, elapsedMs: 700 });
      assert.equal(shown().progress?.filesScanned, 12400, 'the message itself is still applied');
      assert.equal(shown().notification, false, 'the toast does not come back');
      // A scan that replaces the cancelled one is a new scan.
      api.test.deliverScanProgress({ ...p, generation: 2 });
      assert.equal(shown().notification, true, 'the next scan shows its own toast');
      api.test.cancelScanNotification();
      // The scan ends, and the next one may show a toast again.
      api.test.injectScanProgress(undefined);
      api.test.injectScanProgress({ ...p, generation: 3 });
      assert.equal(shown().notification, true);
    } finally {
      await reset();
    }
  });

  it('clears every surface when the server stops mid-scan', async () => {
    try {
      await setSetting('general.showScanningProgress', 'all');
      api.test.injectScanProgress(p);
      assert.equal(shown().notification, true);
      try {
        await api.test.server.stop();
        // No server is running, so no `clippings/status` can have done this:
        // only `onStopped` and `clearProgress()` can.
        assert.equal(api.test.server.running, false);
        assert.deepEqual(surfaces(), [undefined, false, undefined]);
        assert.equal(bar()?.visible, false, 'no scan is left to interrupt');
      } finally {
        await vscode.commands.executeCommand('clippings.restartServer');
        await whenIdle(api);
      }
      assert.deepEqual(surfaces(), [undefined, false, undefined]);
    } finally {
      await reset();
    }
  });
});
