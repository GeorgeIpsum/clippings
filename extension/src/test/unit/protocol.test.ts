import * as assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { buildConfiguration } from '../../config/configuration';
import {
  Method,
  PROTOCOL_VERSION,
  type ChildrenResult,
  type DecorationsParams,
  type DecorationStyle,
  type ScanDiagnosticsResult,
  type ScanProgressParams,
  type ScanRecord,
  type StatusParams,
  type StylesParams,
  type ViewNode,
} from '../../protocol';
import { LspProcess, type Incoming } from './lspProcess';

// Each list must name every field of its TypeScript type (the compiler checks
// that) and exactly the fields the server sends (the tests check that).
const statusFields = {
  instance: 1, scanning: 1, interrupted: 1, needsScan: 1, error: 1, warnings: 1,
  statusBar: 1, badge: 1, viewTitle: 1, hasSubTags: 1, isEmpty: 1,
} satisfies Record<keyof StatusParams, 1>;
const nodeFields = {
  id: 1, label: 1, description: 1, tooltip: 1, icon: 1, hasChildren: 1, defaultExpanded: 1,
  contextValue: 1, resourceUri: 1, command: 1,
} satisfies Record<keyof ViewNode, 1>;
const styleFields = {
  color: 1, backgroundColor: 1, overviewRulerColor: 1, overviewRulerLane: 1, borderRadius: 1, fontStyle: 1,
  fontWeight: 1, textDecoration: 1, isWholeLine: 1, gutterIcon: 1,
} satisfies Record<keyof DecorationStyle, 1>;
const stylesFields = { generation: 1, reset: 1, styles: 1 } satisfies Record<keyof StylesParams, 1>;
const decorationsFields = { uri: 1, version: 1, generation: 1, ranges: 1 } satisfies Record<keyof DecorationsParams, 1>;
const scanDiagnosticsFields = {
  version: 1, protocolVersion: 1, instance: 1, pid: 1, os: 1, arch: 1, threads: 1, uptimeMs: 1, roots: 1, watcher: 1,
  settings: 1, state: 1, index: 1, scan: 1, timings: 1, errors: 1,
} satisfies Record<keyof ScanDiagnosticsResult, 1>;
const scanRecordFields = {
  generation: 1, trigger: 1, startedAt: 1, durationMs: 1, outcome: 1, filesScanned: 1, filesWithTodos: 1, todos: 1,
  filesSkipped: 1, errorCount: 1,
} satisfies Record<keyof ScanRecord, 1>;
// Checked by the compiler only: a fixture scan is too short to send progress.
const scanProgressFields = {
  generation: 1, filesScanned: 1, filesWithTodos: 1, currentFile: 1, elapsedMs: 1,
} satisfies Record<keyof ScanProgressParams, 1>;

function keys(value: unknown): string[] {
  return Object.keys(value as object).sort();
}

describe('protocol mirror against the real server', function () {
  this.timeout(20_000);
  let dir: string;
  let server: LspProcess;

  before(async () => {
    dir = mkdtempSync(join(tmpdir(), 'clippings-protocol-'));
    writeFileSync(join(dir, 'a.ts'), '// TODO first\n// FIXME second\n');
    server = new LspProcess();
    const settings = buildConfiguration({
      groups: {
        general: { problems: 'workspace' },
        highlights: { customHighlight: { TODO: { gutterIcon: true, problemSeverity: 'warning' } } },
        filtering: {},
        tree: {},
        regex: {},
        languages: {},
      },
      contributedLanguages: () => [],
      fileAssociations: () => ({}),
      filesExclude: {},
      searchExclude: {},
      explorerCompactFolders: false,
      viewState: { currentFilter: '', filtered: false, includeGlobs: [], excludeGlobs: [] },
    });
    await server.request('initialize', {
      processId: process.pid,
      workspaceFolders: [{ uri: pathToFileURL(dir).href, name: 'w' }],
      capabilities: {},
      initializationOptions: { protocolVersion: PROTOCOL_VERSION, settings },
    });
    server.notify('initialized', {});
  });

  after(async () => {
    await server.close();
    rmSync(dir, { recursive: true, force: true });
  });

  it('status carries exactly the StatusParams fields', async () => {
    const status = await server.waitFor((m) => m.method === Method.status);
    assert.deepEqual(keys(status.params), keys(statusFields));
  });

  it('children nodes carry exactly the ViewNode fields', async () => {
    await server.waitFor((m) => m.method === Method.treeChanged);
    const result = (await server.request(Method.children, { parent: null })) as ChildrenResult;
    assert.ok(result.nodes.length > 0);
    for (const node of result.nodes) assert.deepEqual(keys(node), keys(nodeFields));
    const root = result.nodes.find((n) => n.contextValue === 'folder');
    assert.ok(root, 'a workspace root node');
    assert.deepEqual(root.icon, { kind: 'codicon', name: 'window', colour: null });
  });

  it('publishes standard diagnostics for the problems settings', async () => {
    const sent = await server.waitFor((m) => {
      const p = m.params as { uri?: string; version?: number } | undefined;
      return m.method === 'textDocument/publishDiagnostics' && !!p?.uri?.endsWith('/a.ts') && p.version === undefined;
    });
    const params = sent.params as { diagnostics: Record<string, unknown>[] };
    assert.deepEqual(keys(params), ['diagnostics', 'uri']);
    assert.equal(params.diagnostics.length, 2);
    for (const d of params.diagnostics) assert.deepEqual(keys(d), ['code', 'message', 'range', 'severity', 'source']);
    assert.deepEqual(
      params.diagnostics.map((d) => [d['code'], d['severity'], d['message'], d['source']]),
      [['TODO', 2, 'first', 'Clippings'], ['FIXME', 3, 'second', 'Clippings']],
    );
  });

  it('scan diagnostics carry exactly the ScanDiagnosticsResult fields', async () => {
    // The first tree change can go out before the startup walk ends.
    await server.waitFor((m) => m.method === Method.status && !(m.params as StatusParams).scanning);
    const d = (await server.request(Method.scanDiagnostics, {})) as ScanDiagnosticsResult;
    assert.deepEqual(keys(d), keys(scanDiagnosticsFields));
    assert.ok(d.scan.last, 'a finished scan');
    assert.deepEqual(keys(d.scan.last), keys(scanRecordFields));
    assert.deepEqual(keys(d.scan), ['completedScans', 'current', 'last']);
    assert.deepEqual(keys(d.roots), ['fromRootFolder', 'scanRoots', 'treeRoots', 'walkedRoots', 'workspaceFolders']);
    assert.deepEqual(keys(d.index), ['admittedDocuments', 'diskFiles', 'diskTodos', 'openDocuments', 'visibleTodos']);
    assert.deepEqual(keys(d.state), ['error', 'interrupted', 'needsScan', 'scanning', 'warnings']);
    assert.deepEqual(keys(d.watcher), ['kind', 'registered']);
    assert.deepEqual(keys(d.timings), ['lastViewBuildMs', 'lastWalkMs']);
    assert.equal(d.protocolVersion, PROTOCOL_VERSION);
    assert.equal(keys(scanProgressFields).length, 5);
  });

  it('styles and decorations carry their fields and tagged colours', async () => {
    const uri = pathToFileURL(join(dir, 'a.ts')).href;
    server.notify('textDocument/didOpen', {
      textDocument: { uri, languageId: 'typescript', version: 3, text: '// TODO first\n// FIXME second\n' },
    });
    const decorations = await server.waitFor((m) => m.method === Method.decorations);
    const params = decorations.params as DecorationsParams;
    assert.deepEqual(keys(params), keys(decorationsFields));
    assert.equal(params.uri, uri);
    assert.equal(params.version, 3);
    assert.deepEqual(keys(params.ranges), ['FIXME', 'TODO']);
    const styles = server.received
      .filter((m) => m.method === Method.styles)
      .map((m) => m.params as StylesParams)
      .find((s) => !s.reset);
    assert.ok(styles, 'a non-reset styles message');
    assert.deepEqual(keys(styles), keys(stylesFields));
    const todo = styles.styles['TODO'];
    assert.ok(todo);
    assert.deepEqual(keys(todo), keys(styleFields));
    assert.deepEqual(todo.color, { theme: 'editor.background' });
    assert.deepEqual(todo.gutterIcon, { kind: 'check', colour: 'green' });
  });

  it('the server accepts the detection settings the client builds', async () => {
    const other = mkdtempSync(join(tmpdir(), 'clippings-detection-'));
    writeFileSync(join(other, 'a.ts'), 'TODO = 1\n// TODO real\n');
    const second = new LspProcess();
    try {
      const settings = buildConfiguration({
        groups: {
          general: {},
          highlights: {},
          filtering: {},
          tree: {},
          regex: { commentAware: true, wholeWordByTag: { BUG: true } },
          languages: { customPatterns: [{ languageIds: ['bicep'], lineComments: ['//'] }, { extensions: ['a'] }] },
        },
        contributedLanguages: () => [{ id: 'bicep', extensions: ['.bicep'] }],
        fileAssociations: () => ({}),
        filesExclude: {},
        searchExclude: {},
        explorerCompactFolders: false,
        viewState: { currentFilter: '', filtered: false, includeGlobs: [], excludeGlobs: [] },
      });
      assert.deepEqual(settings.languageAssociations, {
        bicep: { extensions: ['.bicep'], filenames: [], filenamePatterns: [] },
      });
      await second.request('initialize', {
        processId: process.pid,
        workspaceFolders: [{ uri: pathToFileURL(other).href, name: 'w' }],
        capabilities: {},
        initializationOptions: { protocolVersion: PROTOCOL_VERSION, settings },
      });
      second.notify('initialized', {});
      // The scan is over at the first status that is not scanning; the tree
      // is the scanned one from the next treeChanged on.
      const isDone = (m: Incoming) => m.method === Method.status && (m.params as StatusParams).scanning === false;
      const status = (await second.waitFor(isDone)).params as StatusParams;
      assert.deepEqual(status.warnings, ['languages.customPatterns[1]: no lineComments or blockComments']);
      assert.equal(status.error, null);
      await second.waitFor(
        (m) => m.method === Method.treeChanged && second.received.indexOf(m) > second.received.findIndex(isDone),
      );

      // Walk down to the file: only the comment counts, not the assignment.
      const files: string[] = [];
      const todos: string[] = [];
      const walk = async (parent: ViewNode | null): Promise<void> => {
        const { nodes } = (await second.request(Method.children, { parent: parent?.id ?? null })) as ChildrenResult;
        for (const node of nodes) {
          if (node.contextValue === 'file') files.push(node.label);
          if (parent?.contextValue === 'file') todos.push(node.label);
          if (node.hasChildren) await walk(node);
        }
      };
      await walk(null);
      assert.deepEqual(files, ['a.ts']);
      assert.deepEqual(todos, ['TODO real']);
    } finally {
      await second.close();
      rmSync(other, { recursive: true, force: true });
    }
  });
});
