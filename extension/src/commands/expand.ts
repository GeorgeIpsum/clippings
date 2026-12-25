// Expand Tree and Collapse Tree (spec 7.5), and Toggle Tree Expansion
// (view-toggles spec, sections 2.1 and 4), which follows the `expanded` flag
// and not the nodes opened by hand.

import * as vscode from 'vscode';
import { effectiveView, nextExpanded, viewStateOf } from '../config/configuration';
import { replacesTree, type ConfigurationSync } from '../config/sync';
import type { ViewStateStore } from '../state/viewState';
import type { Expansion } from '../tree/expansion';
import type { TreeProvider } from '../tree/provider';
import { serial } from './serial';

export interface ExpandDeps {
  store: ViewStateStore;
  sync: ConfigurationSync;
  expansion: Expansion;
  provider: TreeProvider;
}

/** Resets expansion after a push: at the server's root refresh if one is coming. */
export function resetExpansion(deps: Pick<ExpandDeps, 'expansion' | 'provider'>, replaced: boolean): void {
  deps.expansion.reset(replaced);
  if (!replaced) deps.provider.refreshAll();
}

export function registerExpandCommands(deps: ExpandDeps): vscode.Disposable[] {
  const setExpanded = async (expanded: boolean) => {
    await deps.store.setFlags({ expanded });
    resetExpansion(deps, replacesTree(deps.sync.push()));
  };
  return [
    vscode.commands.registerCommand('clippings.expand', () => setExpanded(true)),
    vscode.commands.registerCommand('clippings.collapse', () => setExpanded(false)),
    vscode.commands.registerCommand(
      'clippings.toggleTreeExpansion',
      // Reads storage, so it sees what the run before it wrote. Whether
      // anything is collapsible is the manifest enablement's concern.
      serial(() =>
        setExpanded(nextExpanded(effectiveView(deps.sync.current.tree, viewStateOf(deps.store.snapshot())))),
      ),
    ),
  ];
}
