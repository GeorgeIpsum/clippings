import * as assert from 'node:assert/strict';
import { basename } from 'node:path';
import * as vscode from 'vscode';
import type { Snapshot } from '../../scanDiagnostics/snapshot';
import type { ClippingsApi } from '../../testApi';
import { DEFAULT_TREE } from './fixture';
import { getApi, treeBecomes, whenIdle, workspacePath } from './helpers';

async function exported(): Promise<{ document: vscode.TextDocument; snapshot: Snapshot }> {
  await vscode.commands.executeCommand('clippings.exportScanDiagnostics');
  const document = vscode.window.activeTextEditor?.document;
  assert.ok(document, 'a diagnostics editor');
  return { document, snapshot: JSON.parse(document.getText()) as Snapshot };
}

describe('export scan diagnostics', () => {
  let api: ClippingsApi;

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await treeBecomes(api, DEFAULT_TREE);
  });

  afterEach(async () => {
    await vscode.commands.executeCommand('workbench.action.closeAllEditors');
  });

  it('opens a JSON snapshot of the scan state', async () => {
    const { document, snapshot } = await exported();
    assert.equal(document.uri.scheme, 'clippings-export');
    assert.match(document.uri.path, /^\/clippings-scan-diagnostics-\d{8}-\d{6}\.json$/);
    assert.equal(document.languageId, 'json');
    // A Windows window may show the document with CRLF line ends.
    const text = document.getText().replaceAll('\r\n', '\n');
    assert.ok(text.startsWith('{\n  "schemaVersion": 1,'), 'two-space indentation');
    assert.equal(snapshot.serverUnavailable, null);
    assert.equal(snapshot.extension.version, api.version);
    assert.equal(snapshot.extension.clientSettings.showScanningProgress, 'status bar');
    assert.deepEqual([snapshot.serverProcess.running, snapshot.serverProcess.pid], [true, api.test.server.pid]);
    assert.equal(snapshot.serverProcess.binary?.version, snapshot.server?.version);
    assert.equal(snapshot.serverProcess.lastStartError, null);
    const walked = snapshot.server?.roots.walkedRoots ?? [];
    assert.equal(walked.length, 1);
    assert.ok(walked[0]?.replaceAll('\\', '/').endsWith(`/${basename(workspacePath())}`), walked[0]);
    assert.equal(snapshot.server?.scan.last?.outcome, 'completed');
  });

  it('opens a new document on each run, also within one second', async () => {
    const first = await exported();
    const second = await exported();
    assert.notEqual(second.document.uri.toString(), first.document.uri.toString());
    const uptime = (s: Snapshot) => s.server?.uptimeMs ?? 0;
    assert.ok(uptime(second.snapshot) > uptime(first.snapshot), 'the second document holds the second answer');
  });

  it('still opens a document when the server is stopped', async () => {
    await api.test.server.stop();
    try {
      const { snapshot } = await exported();
      assert.equal(snapshot.server, null);
      assert.equal(snapshot.serverUnavailable, 'not running');
      assert.deepEqual([snapshot.serverProcess.running, snapshot.serverProcess.pid], [false, null]);
    } finally {
      await vscode.commands.executeCommand('clippings.restartServer');
      await whenIdle(api);
    }
  });
});
