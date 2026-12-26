import * as assert from 'node:assert/strict';
import { DEFAULT_BUTTONS } from '../../config/clientSettings';
import { PROTOCOL_VERSION, type ScanDiagnosticsResult, type Settings } from '../../protocol';
import {
  buildSnapshot,
  clientFacts,
  homeRelative,
  snapshotName,
  type ExtensionFacts,
  type ServerProcessInfo,
} from '../../scanDiagnostics/snapshot';
import { settleWithin } from '../../server/settle';

const extension: ExtensionFacts = {
  version: '0.2.0',
  protocolVersion: PROTOCOL_VERSION,
  vscodeVersion: '1.96.0',
  platform: 'darwin',
  arch: 'arm64',
  remoteName: null,
  workspaceTrusted: true,
  workspaceFolders: 1,
  clientSettings: {
    showScanningProgress: 'status bar',
    statusBarClickBehaviour: 'reveal',
    buttons: DEFAULT_BUTTONS,
    scopes: 0,
    serverPathSet: false,
    serverLogLevel: 'info',
    traceServer: 'off',
  },
};

const serverProcess: ServerProcessInfo = {
  running: true,
  pid: 4242,
  binary: {
    source: 'bundled',
    path: '/Users/g/.vscode/extensions/x/bin/clippings',
    version: '0.2.0',
    target: 'aarch64-apple-darwin',
  },
  recentCrashes: 1,
  lastStartError: 'spawn /Users/g/bin/clippings ENOENT',
};

const server: ScanDiagnosticsResult = {
  version: '0.2.0',
  protocolVersion: PROTOCOL_VERSION,
  instance: '1092-18f3',
  pid: 4242,
  os: 'macos',
  arch: 'aarch64',
  threads: 10,
  uptimeMs: 81234,
  roots: {
    workspaceFolders: ['~/src/app'],
    treeRoots: ['~/src/app'],
    scanRoots: ['~/src/app'],
    walkedRoots: ['~/src/app'],
    fromRootFolder: false,
  },
  watcher: { kind: 'client', registered: true },
  settings: { general: { showScanningProgress: 'status bar' } } as unknown as Settings,
  state: { scanning: false, interrupted: false, needsScan: false, error: null, warnings: [] },
  index: { diskFiles: 1, diskTodos: 2, openDocuments: 0, admittedDocuments: 0, visibleTodos: 2 },
  scan: { current: null, last: null, completedScans: 0 },
  timings: { lastViewBuildMs: 3, lastWalkMs: null },
  errors: [],
};

describe('scan diagnostics', () => {
  it('builds the snapshot around a server answer', () => {
    const s = buildSnapshot({
      now: new Date(Date.UTC(2026, 11, 25, 10, 15, 30, 400)),
      extension,
      serverProcess,
      server,
      home: '/Users/g',
    });
    assert.deepEqual(Object.keys(s), [
      'schemaVersion',
      'generatedAt',
      'extension',
      'serverProcess',
      'server',
      'serverUnavailable',
    ]);
    assert.equal(s.schemaVersion, 1);
    assert.equal(s.generatedAt, '2026-12-25T10:15:30Z');
    assert.deepEqual(s.extension, extension);
    assert.deepEqual(s.server, server);
    assert.equal(s.serverUnavailable, null);
  });

  it('still builds one when the server cannot answer', () => {
    const s = buildSnapshot({
      now: new Date(),
      extension,
      serverProcess,
      server: 'timed out after 2000 ms',
      home: '/Users/g',
    });
    assert.equal(s.server, null);
    assert.equal(s.serverUnavailable, 'timed out after 2000 ms');
  });

  it('replaces the home directory in every string', () => {
    const s = buildSnapshot({ now: new Date(), extension, serverProcess, server, home: '/Users/g' });
    assert.equal(s.serverProcess.binary?.path, '~/.vscode/extensions/x/bin/clippings');
    assert.equal(s.serverProcess.lastStartError, 'spawn ~/bin/clippings ENOENT');
    const failed = buildSnapshot({
      now: new Date(),
      extension,
      serverProcess,
      server: 'request failed: cannot read /Users/g/a',
      home: '/Users/g',
    });
    assert.equal(failed.serverUnavailable, 'request failed: cannot read ~/a');
    assert.equal(homeRelative('/Users/gina/x', '/Users/g'), '/Users/gina/x');
    assert.equal(homeRelative('c:\\Users\\g\\src', 'C:\\Users\\g'), '~\\src');
    assert.equal(homeRelative('/Users/g/x', ''), '/Users/g/x');
  });

  // The cases of `home_relative` in scan_diagnostics.rs: both sides must agree.
  it('follows the same home rule as the server', () => {
    const h = '/Users/g';
    assert.equal(homeRelative('/Users/g', h), '~');
    assert.equal(homeRelative('/Users/g/', '/Users/g/'), '~/');
    assert.equal(homeRelative('/Users/g/a: Permission denied (see /Users/g/b)', h), '~/a: Permission denied (see ~/b)');
    for (const same of [
      '/Users/g.bak/x',
      '/Users/g-old',
      '/Users/gé/x',
      '/mnt/Users/g/x',
      'file:///Users/g/x',
      'src/**/*.ts',
    ]) {
      assert.equal(homeRelative(same, h), same);
    }
    assert.equal(homeRelative('/Users/g/x', '/'), '/Users/g/x');
    // Globs from the view state use slashes, and Debug-formatted messages double the backslashes.
    for (const home of ['C:\\Users\\g', 'C:/Users/g', 'C:\\Users\\g\\']) {
      for (const [text, want] of [
        ['C:/Users/g/src/**/*', '~/src/**/*'],
        ['c:/Users/g', '~'],
        ['C:\\Users\\g\\src', '~\\src'],
        [String.raw`invalid glob "C:\\Users\\g\\{a"`, String.raw`invalid glob "~\\{a"`],
        ['C:/Users/gina/x', 'C:/Users/gina/x'],
        [String.raw`C:\\Users\\gina`, String.raw`C:\\Users\\gina`],
        ['D:/Users/g/x', 'D:/Users/g/x'],
      ]) {
        assert.equal(homeRelative(text, home), want, `home ${home}`);
      }
    }
    assert.equal(homeRelative('\\Users\\g\\x', h), '\\Users\\g\\x', 'a Unix home matches exactly');
  });

  it('names the document by local date and time', () => {
    assert.equal(snapshotName(new Date(2026, 11, 25, 10, 15, 30)), 'clippings-scan-diagnostics-20261225-101530.json');
    assert.equal(snapshotName(new Date(2027, 0, 5, 3, 4, 9)), 'clippings-scan-diagnostics-20270105-030409.json');
  });

  it('summarises the client-only settings without their values', () => {
    const settings = {
      general: { showScanningProgress: 'all' },
      filtering: { scopes: [{}, {}] },
      tree: {},
    } as unknown as Settings;
    const facts = clientFacts(settings, { path: '  ', logLevel: 'debug', trace: 'off' });
    assert.deepEqual(facts, {
      showScanningProgress: 'all',
      statusBarClickBehaviour: 'reveal',
      buttons: DEFAULT_BUTTONS,
      scopes: 2,
      serverPathSet: false,
      serverLogLevel: 'debug',
      traceServer: 'off',
    });
    const set = clientFacts(settings, { path: '/opt/clippings', logLevel: 'info', trace: 'off' });
    assert.equal(set.serverPathSet, true);
  });

  it('settleWithin gives up after the timeout and swallows a late failure', async () => {
    let fail: (e: Error) => void = () => undefined;
    const late = new Promise<number>((_, reject) => (fail = reject));
    assert.equal(await settleWithin(late, 20), 'timeout');
    fail(new Error('late')); // must not become an unhandled rejection
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(await settleWithin(Promise.resolve(7), 1000), 7);
    await assert.rejects(settleWithin(Promise.reject(new Error('boom')), 1000), /boom/);
  });
});
