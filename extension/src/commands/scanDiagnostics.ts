// Export Scan Diagnostics: a JSON snapshot of the scan state for a bug
// report, opened with or without a running server.

import { homedir } from 'node:os';
import * as vscode from 'vscode';
import { exportUri, type ExportDocuments } from '../export/documents';
import { PROTOCOL_VERSION, type Settings } from '../protocol';
import { buildSnapshot, clientFacts, SCAN_DIAGNOSTICS_TIMEOUT_MS, snapshotName } from '../scanDiagnostics/snapshot';
import type { ServerConnection } from '../server/connection';

export function registerScanDiagnostics(deps: {
  server: ServerConnection;
  documents: ExportDocuments;
  settings: () => Settings;
  /** The extension's own version. */
  version: string;
}): vscode.Disposable[] {
  const { server, documents, settings, version } = deps;
  let runs = 0;
  return [
    vscode.commands.registerCommand('clippings.exportScanDiagnostics', async () => {
      const answer = await server.scanDiagnostics(SCAN_DIAGNOSTICS_TIMEOUT_MS);
      const config = vscode.workspace.getConfiguration('clippings');
      // A hand-edited settings file can hold a value of any type.
      const text = (key: string, fallback: string) => {
        const value = config.get<unknown>(key);
        return typeof value === 'string' ? value : fallback;
      };
      const now = new Date();
      const snapshot = buildSnapshot({
        now,
        extension: {
          version,
          protocolVersion: PROTOCOL_VERSION,
          vscodeVersion: vscode.version,
          platform: process.platform,
          arch: process.arch,
          remoteName: vscode.env.remoteName ?? null,
          workspaceTrusted: vscode.workspace.isTrusted,
          workspaceFolders: vscode.workspace.workspaceFolders?.length ?? 0,
          clientSettings: clientFacts(settings(), {
            path: text('server.path', ''),
            logLevel: text('server.logLevel', 'info'),
            trace: text('trace.server', 'off'),
          }),
        },
        serverProcess: server.processInfo,
        server: answer,
        home: homedir(),
      });
      // Two runs in one second share a name. The query keeps their documents
      // apart: VS Code would show the first one's content for both.
      const uri = exportUri(`/${snapshotName(now)}`).with({ query: String(++runs) });
      documents.set(uri, JSON.stringify(snapshot, null, 2));
      const document = await vscode.workspace.openTextDocument(uri);
      await vscode.window.showTextDocument(document, { preview: true });
    }),
  ];
}
