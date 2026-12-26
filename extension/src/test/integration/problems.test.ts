// Todos as diagnostics, end to end: the server publishes them, the language
// client files them, and VS Code lists them (the Problems panel reads the
// same collection as `vscode.languages.getDiagnostics`).

import * as assert from 'node:assert/strict';
import { copyFileSync, rmSync } from 'node:fs';
import * as vscode from 'vscode';
import type { ClippingsApi } from '../../testApi';
import { DEFAULT_TREE } from './fixture';
import { getApi, itemAt, setSetting, treeBecomes, waitFor, whenIdle, workspacePath } from './helpers';

const ours = (d: vscode.Diagnostic) => d.source === 'Clippings';
const mine = (uri: vscode.Uri) => vscode.languages.getDiagnostics(uri).filter(ours);
const withCode = (uri: vscode.Uri, code: string) => mine(uri).filter((d) => d.code === code);

/** Waits until VS Code lists exactly `count` of our diagnostics for `uri`. */
const listed = (what: string, uri: vscode.Uri, count: number) =>
  waitFor(what, () => mine(uri).length === count, [vscode.languages.onDidChangeDiagnostics]);

describe('problems', () => {
  let api: ClippingsApi;
  let app: vscode.Uri;
  // A copy of `lib/notes.rs` that no test opens. VS Code keeps a document open
  // for a while after its editor closes, and by now other suites have opened
  // every file of the fixture.
  const unopenedPath = workspacePath('lib', 'unopened.rs');
  const unopened = vscode.Uri.file(unopenedPath);

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    app = vscode.Uri.file(workspacePath('src', 'app.ts'));
    copyFileSync(workspacePath('lib', 'notes.rs'), unopenedPath);
    await vscode.commands.executeCommand('clippings.refresh');
    await waitFor(
      'unopened.rs in the tree',
      () => itemAt(api, 'workspace', 'lib', 'unopened.rs').catch(() => undefined),
      [api.test.tree.onDidChange, api.test.server.onStatus],
    );
  });

  after(async () => {
    rmSync(unopenedPath, { force: true });
    await vscode.commands.executeCommand('clippings.refresh');
    await treeBecomes(api, DEFAULT_TREE);
  });

  afterEach(async () => {
    // A test that failed halfway may leave an edit; closing a dirty editor
    // would ask about it.
    await vscode.commands.executeCommand('workbench.action.files.revert');
    await setSetting('general.problems', undefined);
    await setSetting('highlights.customHighlight', undefined);
    await vscode.commands.executeCommand('workbench.action.closeAllEditors');
    await waitFor(
      'no diagnostics left for the next test',
      () => vscode.languages.getDiagnostics().every(([, list]) => !list.some(ours)),
      [vscode.languages.onDidChangeDiagnostics],
    );
  });

  it('shows nothing while the setting is none', async () => {
    const editor = await vscode.window.showTextDocument(app);
    const uri = editor.document.uri.toString();
    await waitFor('decorations', () => api.test.decorations.entry(uri), [api.test.decorations.onApplied]);
    assert.deepEqual(mine(app), []);
  });

  it('lists an open file with the severity of each tag', async () => {
    await setSetting('highlights.customHighlight', {
      FIXME: { icon: 'flame', problemSeverity: 'warning' },
      HACK: { problemSeverity: 'none' },
    });
    await setSetting('general.problems', 'open files');
    await vscode.window.showTextDocument(app);
    await listed('the TODO and the FIXME of app.ts', app, 2);

    const [fixme] = withCode(app, 'FIXME');
    assert.ok(fixme, 'a FIXME entry');
    assert.equal(fixme.severity, vscode.DiagnosticSeverity.Warning);
    assert.equal(fixme.message, 'handle the error path');
    assert.ok(fixme.range.isEqual(new vscode.Range(3, 5, 3, 10)), JSON.stringify(fixme.range));

    const [todo] = withCode(app, 'TODO');
    assert.ok(todo, 'a TODO entry');
    assert.equal(todo.severity, vscode.DiagnosticSeverity.Information);
    assert.ok(todo.range.isEqual(new vscode.Range(1, 5, 1, 9)), JSON.stringify(todo.range));

    assert.deepEqual(withCode(app, 'HACK'), []);
    assert.deepEqual(mine(unopened), [], 'the scope is open files');
  });

  it('follows an unsaved edit', async () => {
    await setSetting('general.problems', 'open files');
    const editor = await vscode.window.showTextDocument(app);
    await listed('the todos of app.ts', app, 3);

    await editor.edit((e) => e.insert(new vscode.Position(0, 0), '// BUG inserted at the top\n'));
    await listed('the inserted BUG', app, 4);
    const [bug] = withCode(app, 'BUG');
    assert.ok(bug, 'a BUG entry');
    assert.ok(bug.range.isEqual(new vscode.Range(0, 3, 0, 6)), JSON.stringify(bug.range));
    assert.equal(withCode(app, 'TODO')[0]?.range.start.line, 2);

    await vscode.commands.executeCommand('workbench.action.files.revert');
    await listed('the todos of the reverted app.ts', app, 3);
    assert.deepEqual(withCode(app, 'BUG'), []);
  });

  it('workspace scope adds unopened files, and none clears everything', async () => {
    await setSetting('general.problems', 'workspace');
    await listed('the unopened file', unopened, 1);
    const [note] = mine(unopened);
    assert.ok(note, 'an entry for unopened.rs');
    // The continuation lines of the comment are not part of the todo.
    assert.equal(note.message, 'first line of a long note');
    assert.ok(note.range.isEqual(new vscode.Range(0, 3, 0, 7)), JSON.stringify(note.range));
    assert.equal(note.severity, vscode.DiagnosticSeverity.Information);

    await vscode.window.showTextDocument(app);
    await listed('the todos of app.ts', app, 3);

    // Narrowing the scope clears the unopened file and keeps the open one. A
    // wait on a change, because the workspace pass runs after a delay: checking
    // for absence right after a switch passes whatever the pass does.
    await setSetting('general.problems', 'open files');
    await listed('unopened.rs cleared by the open files scope', unopened, 0);
    assert.equal(mine(app).length, 3, 'the open file keeps its entries');

    await setSetting('general.problems', undefined);
    await waitFor('no diagnostics', () => mine(app).length === 0 && mine(unopened).length === 0, [
      vscode.languages.onDidChangeDiagnostics,
    ]);
  });
});
