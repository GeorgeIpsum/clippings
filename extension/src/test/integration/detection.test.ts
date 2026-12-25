import { rmSync, writeFileSync } from 'node:fs';
import * as vscode from 'vscode';
import type { ClippingsApi } from '../../testApi';
import { DEFAULT_TREE } from './fixture';
import { getApi, setSetting, treeBecomes, whenIdle, workspacePath } from './helpers';

describe('comment-aware detection', () => {
  let api: ClippingsApi;

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await treeBecomes(api, DEFAULT_TREE);
  });

  it('drops a tag that is not in a comment when commentAware is turned on', async () => {
    // The default regex matches a tag at the start of a line, comment or not.
    // Each change on disk is followed by a rescan, so the test checks the
    // setting and does not wait on the file watcher.
    const path = workspacePath('src', 'flags.ts');
    try {
      writeFileSync(path, 'TODO = 1\n');
      await vscode.commands.executeCommand('clippings.refresh');
      await treeBecomes(api, [...DEFAULT_TREE, '    flags.ts', '      TODO = 1']);
      await setSetting('regex.commentAware', true, vscode.ConfigurationTarget.Workspace);
      await treeBecomes(api, DEFAULT_TREE);
    } finally {
      await setSetting('regex.commentAware', undefined, vscode.ConfigurationTarget.Workspace);
      rmSync(path, { force: true });
    }
    await vscode.commands.executeCommand('clippings.refresh');
    await treeBecomes(api, DEFAULT_TREE);
  });
});
