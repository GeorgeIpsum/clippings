// Composition root: builds each part of the extension and wires them to the
// server connection.

import * as vscode from 'vscode';
import { registerExpandCommands, resetExpansion } from './commands/expand';
import { registerFilterCommands } from './commands/filters';
import { registerGoToCommands } from './commands/goTo';
import { registerNavigationCommands } from './commands/navigation';
import { registerScanCommands } from './commands/scan';
import { registerScanDiagnostics } from './commands/scanDiagnostics';
import { needsRestart, registerServerCommands } from './commands/server';
import { registerSettingCommands } from './commands/settings';
import { registerStatusBarCommand } from './commands/statusBar';
import { registerViewCommands } from './commands/view';
import { scanProgressMode } from './config/clientSettings';
import { affectsServer, readConfiguration } from './config/read';
import { ConfigurationSync, replacesTree, usesLanguageIds } from './config/sync';
import { SettingWriter } from './config/writes';
import { ContextKeys } from './context/apply';
import { contextValues } from './context/keys';
import { DecorationManager } from './decorations/manager';
import { ExportDocuments, registerExport } from './export/documents';
import { IconFiles } from './icons/files';
import { IconResolver } from './icons/resolver';
import { invalidIcons } from './icons/svg';
import { TodoTreeImporter } from './importer/run';
import type { StatusParams } from './protocol';
import { ServerConnection } from './server/connection';
import { ViewStateStore } from './state/viewState';
import { StatusController } from './status/controller';
import { OnceNotice } from './status/presentation';
import type { ClippingsApi } from './testApi';
import { Expansion } from './tree/expansion';
import { NodeCache } from './tree/nodeCache';
import { LineFlash } from './tree/open';
import { TreeProvider } from './tree/provider';
import { Revealer } from './tree/reveal';
import { testItem } from './tree/testItems';
import { Prompts } from './ui/prompts';

let connection: ServerConnection | undefined;

export function activate(context: vscode.ExtensionContext): ClippingsApi {
  const log = vscode.window.createOutputChannel('Clippings', { log: true });
  const store = new ViewStateStore(context.workspaceState);
  const prompts = new Prompts();
  const activeUri = () => vscode.window.activeTextEditor?.document.uri.toString() ?? null;
  const server = new ServerConnection({
    context,
    log,
    settings: () => sync.current,
    activeUri,
    error: (message, ...actions) => prompts.message('error', message, ...actions),
  });
  connection = server;
  const sync = new ConfigurationSync(
    () => readConfiguration(store.snapshot()),
    (settings) => server.configure(settings),
  );
  let lastStatus: StatusParams | undefined;
  let statusFromRunningServer = false;
  const contextKeys = new ContextKeys();
  const updateContext = () => void contextKeys.apply(contextValues(sync.current, lastStatus));
  sync.onPush(updateContext);
  updateContext();

  const icons = new IconResolver(
    new IconFiles(vscode.Uri.joinPath(context.globalStorageUri, 'icons').fsPath),
    vscode.Uri.joinPath(context.extensionUri, 'resources', 'todo-default.svg'),
  );
  const decorations = new DecorationManager(icons, log);
  const cache = new NodeCache();
  const expansion = new Expansion(store);
  const provider = new TreeProvider(server, cache, {
    icons,
    itemId: (id) => expansion.itemId(id),
    expanded: (node) => expansion.expanded(node),
  });
  const treeView = vscode.window.createTreeView('clippings-view', { treeDataProvider: provider });
  const revealer = new Revealer({
    find: (uri, line) => server.find(uri, line),
    cache,
    view: treeView,
    settings: () => sync.current,
    log,
  });
  const flash = new LineFlash();
  const writer = new SettingWriter(prompts);
  const statusController = new StatusController(treeView, prompts, scanProgressMode(sync.current));
  sync.onPush(() => statusController.setMode(scanProgressMode(sync.current)));
  const exportDocuments = new ExportDocuments();
  const manifest = context.extension.packageJSON as { version: string };
  const iconWarnings = new OnceNotice();
  const checkIcons = () => {
    const bad = invalidIcons(sync.current);
    const notice = iconWarnings.next(bad.length > 0 ? [`Invalid icons: ${bad.join(', ')}`] : []);
    if (notice) void prompts.message('warning', notice);
  };
  sync.onPush(checkIcons);
  checkIcons();

  context.subscriptions.push(
    log,
    server,
    provider,
    treeView,
    ...registerServerCommands(server, log),
    revealer,
    flash,
    ...registerExpandCommands({ store, sync, expansion, provider }),
    ...registerNavigationCommands(revealer, flash),
    ...registerViewCommands({ store, sync, expansion, provider, prompts }),
    ...registerFilterCommands({ store, sync, cache, prompts, writer }),
    ...registerSettingCommands(writer, prompts),
    ...registerGoToCommands(server),
    ...registerExport(server, exportDocuments),
    ...registerScanDiagnostics({
      server,
      documents: exportDocuments,
      settings: () => sync.current,
      version: manifest.version,
    }),
    statusController,
    registerStatusBarCommand({ sync, writer, prompts, view: treeView }),
    ...registerScanCommands(server),
    // A new server has not reported yet: `lastStatus` is its predecessor's.
    server.onRunning(() => {
      statusFromRunningServer = false;
      statusController.clearProgress();
    }),
    // A server that dies mid-scan sends no final status.
    server.onStopped(() => statusController.clearProgress()),
    server.onScanProgress((p) => statusController.progress(p)),
    server.onStatus((s) => {
      lastStatus = s;
      statusFromRunningServer = true;
      updateContext();
      statusController.update(s);
    }),
    decorations,
    server.onNewInstance(() => {
      provider.reset();
      decorations.reset();
    }),
    server.onStyles((p) => decorations.onStyles(p)),
    server.onDecorations((p) => decorations.onDecorations(p)),
    vscode.window.onDidChangeVisibleTextEditors((editors) => decorations.onVisibleEditors(editors)),
    vscode.workspace.onDidCloseTextDocument((d) => decorations.onDocumentClosed(d)),
    server.onTreeChanged((p) => {
      if (p.refresh.includes(null)) expansion.onRootRefresh();
      provider.refresh(p.refresh);
    }),
    treeView.onDidExpandElement((e) => expansion.set(e.element, true)),
    treeView.onDidCollapseElement((e) => expansion.set(e.element, false)),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (needsRestart(e)) {
        sync.push();
        void server.restart();
        return;
      }
      if (!affectsServer(e)) return;
      const push = sync.push();
      if (e.affectsConfiguration('clippings.tree.expanded')) {
        resetExpansion({ expansion, provider }, replacesTree(push));
      }
    }),
    // Installing or removing a language extension changes the associations
    // sent for the language ids that custom patterns name.
    vscode.extensions.onDidChange(() => {
      if (usesLanguageIds(sync.current)) sync.push();
    }),
    vscode.window.onDidChangeActiveTextEditor((editor) => {
      server.activeEditor(activeUri());
      revealer.onActiveEditor(editor);
    }),
  );
  const importer = new TodoTreeImporter(context, prompts, log, writer);
  context.subscriptions.push(
    vscode.commands.registerCommand('clippings.importTodoTreeSettings', () => importer.run()),
  );
  void server.start();
  void importer.offer();

  return {
    version: manifest.version,
    test: {
      prompts,
      offerImport: () => importer.offer(),
      viewState: () => store.snapshot(),
      contextKeys: () => contextKeys.values,
      statusBar: () => statusController.shown,
      scanProgress: () => statusController.shownProgress,
      cancelScanNotification: () => statusController.cancelNotification(),
      injectScanProgress: (p) => {
        if (!lastStatus) throw new Error('no status to inject scan progress into');
        if (!p) return statusController.update(lastStatus);
        statusController.update({ ...lastStatus, scanning: true, interrupted: false });
        statusController.progress(p);
      },
      deliverScanProgress: (p) => statusController.progress(p),
      decorations: {
        onApplied: decorations.onApplied,
        entry: (uri) => decorations.entry(uri),
        get generation() {
          return decorations.currentGeneration;
        },
        get styleKeys() {
          return decorations.styleKeys;
        },
        appliedKeys: (editor) => decorations.appliedKeys(editor),
        options: (key) => decorations.options(key),
      },
      server: {
        get running() {
          return server.running;
        },
        get pid() {
          return server.pid;
        },
        onStatus: server.onStatus,
        onRunning: server.onRunning,
        onGaveUp: server.onGaveUp,
        stop: () => server.stop(),
        setStartTimeout: (ms) => (server.startTimeoutMs = ms),
        status: () => lastStatus,
        get reported() {
          return statusFromRunningServer;
        },
      },
      tree: {
        view: treeView,
        onDidChange: provider.onDidChangeTreeData,
        refresh: () => provider.refreshAll(),
        items: async (parent) => {
          const ids = await provider.getChildren(parent);
          return ids.map((id) => testItem(id, provider.getTreeItem(id)));
        },
        get epoch() {
          return expansion.currentEpoch;
        },
        lastFlash: () => flash.last,
        perf: provider.perf,
        node: (id) => cache.get(id),
      },
    },
  };
}

export async function deactivate(): Promise<void> {
  await connection?.stop();
  connection = undefined;
}
