import * as assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import * as vscode from 'vscode';
import type { ClippingsApi } from '../../testApi';
import type { TestItem } from '../../tree/testItems';
import { getApi, treeBecomes, waitFor, whenIdle, workspacePath } from './helpers';
import { DEFAULT_TREE } from './fixture';

/** Every item with children, depth first. */
async function containers(api: ClippingsApi, parent?: string): Promise<TestItem[]> {
  const out: TestItem[] = [];
  for (const item of await api.test.tree.items(parent)) {
    if (item.state === 'none') continue;
    out.push(item, ...(await containers(api, item.id)));
  }
  return out;
}

async function allContainers(api: ClippingsApi, state: 'expanded' | 'collapsed'): Promise<TestItem[]> {
  return waitFor(
    `every container ${state}`,
    async () => {
      const items = await containers(api);
      return items.length > 0 && items.every((i) => i.state === state) ? items : undefined;
    },
    [api.test.tree.onDidChange],
  );
}

describe('expand and collapse', () => {
  let api: ClippingsApi;

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await treeBecomes(api, DEFAULT_TREE);
    await vscode.commands.executeCommand('clippings-view.focus');
  });

  after(async () => {
    await vscode.commands.executeCommand('clippings.collapse');
    await allContainers(api, 'collapsed');
  });

  it('Expand Tree expands every node under a new epoch', async () => {
    const epoch = api.test.tree.epoch;
    await vscode.commands.executeCommand('clippings.expand');
    const items = await allContainers(api, 'expanded');
    assert.ok(api.test.tree.epoch > epoch);
    for (const item of items) assert.equal(item.itemId, `${api.test.tree.epoch}/${item.id}`);
  });

  it('Collapse Tree collapses every node under a new epoch', async () => {
    const epoch = api.test.tree.epoch;
    await vscode.commands.executeCommand('clippings.collapse');
    await allContainers(api, 'collapsed');
    assert.ok(api.test.tree.epoch > epoch);
  });

  const flips = 'Toggle Tree Expansion expands a collapsed tree and collapses an expanded one, each under a new epoch';
  it(flips, async () => {
    let epoch = api.test.tree.epoch;
    await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
    const items = await allContainers(api, 'expanded');
    assert.equal(api.test.viewState().expanded, true);
    assert.ok(api.test.tree.epoch > epoch);
    for (const item of items) assert.equal(item.itemId, `${api.test.tree.epoch}/${item.id}`);
    epoch = api.test.tree.epoch;
    await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
    await allContainers(api, 'collapsed');
    assert.equal(api.test.viewState().expanded, false);
    assert.ok(api.test.tree.epoch > epoch);
  });

  it('Toggle Tree Expansion follows the flag, not nodes opened by hand', async () => {
    const [, root] = await api.test.tree.items();
    assert.ok(root);
    await api.test.tree.view.reveal(root.id, { expand: true, focus: false, select: false });
    await waitFor('the root expanded', async () => (await api.test.tree.items())[1]?.state === 'expanded', [
      api.test.tree.view.onDidExpandElement,
    ]);
    assert.equal(api.test.viewState().expanded, false, 'opening a node does not set the flag');
    await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
    await allContainers(api, 'expanded');
    await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
    await allContainers(api, 'collapsed');
  });

  it('two toggles nobody waited for end in the original state under a new epoch', async () => {
    const epoch = api.test.tree.epoch;
    const toggle = () => vscode.commands.executeCommand('clippings.toggleTreeExpansion');
    await Promise.all([toggle(), toggle()]);
    assert.equal(api.test.viewState().expanded, false);
    await waitFor('a new epoch', () => api.test.tree.epoch > epoch, [api.test.tree.onDidChange]);
    await allContainers(api, 'collapsed');
  });

  it('Toggle Tree Expansion still runs through executeCommand when nothing is collapsible', async () => {
    await vscode.commands.executeCommand('clippings.showTagsOnlyView');
    try {
      assert.equal(api.test.contextKeys()['clippings-collapsible'], false);
      await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
      assert.equal(api.test.viewState().expanded, true);
      await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
      assert.equal(api.test.viewState().expanded, false);
    } finally {
      await vscode.commands.executeCommand('clippings.showTreeView');
    }
    await treeBecomes(api, DEFAULT_TREE);
  });

  it('records expanding and collapsing one node on the client', async () => {
    const [, root] = await api.test.tree.items();
    assert.ok(root);
    await api.test.tree.view.reveal(root.id, { expand: true, focus: false, select: false });
    const [docs, lib] = await waitFor(
      'the root expanded',
      async () => {
        const [, r] = await api.test.tree.items();
        return r?.state === 'expanded' ? api.test.tree.items(r.id) : undefined;
      },
      [api.test.tree.view.onDidExpandElement],
    );
    assert.ok(docs && lib);
    assert.equal(docs.state, 'collapsed', 'siblings keep the default');
    await api.test.tree.view.reveal(docs.id, { expand: true, focus: false, select: false });
    await waitFor(
      'docs expanded',
      async () => (await api.test.tree.items(root.id))[0]?.state === 'expanded',
      [api.test.tree.view.onDidExpandElement],
    );
  });

  it('keeps the epoch across ordinary changes', async () => {
    const epoch = api.test.tree.epoch;
    const path = workspacePath('docs', 'plan.md');
    const original = readFileSync(path, 'utf8');
    const expected = [...DEFAULT_TREE];
    expected.splice(expected.indexOf('      [x] pick a name') + 1, 0, '      [ ] another item');
    try {
      writeFileSync(path, original + '- [ ] another item\n');
      await treeBecomes(api, expected);
      assert.equal(api.test.tree.epoch, epoch);
    } finally {
      writeFileSync(path, original);
    }
    await treeBecomes(api, DEFAULT_TREE);
  });
});
