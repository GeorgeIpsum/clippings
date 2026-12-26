import * as assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

interface Command {
  command: string;
  title: string;
  category: string;
  icon?: string;
  enablement?: string;
}
interface MenuItem {
  command: string;
  when?: string;
  group?: string;
}
interface Setting {
  scope?: string;
  default?: unknown;
  type?: string;
  markdownDescription?: string;
  enum?: string[];
  markdownEnumDescriptions?: string[];
}
interface Manifest {
  publisher: string;
  license: string;
  repository: { type: string; url: string };
  scripts: Record<string, string>;
  engines: { vscode: string };
  extensionKind: string[];
  activationEvents: string[];
  capabilities: {
    untrustedWorkspaces: { supported: string; restrictedConfigurations: string[] };
    virtualWorkspaces: boolean;
  };
  contributes: {
    commands: Command[];
    menus: Record<string, MenuItem[]>;
    configuration: { title: string; order: number; properties: Record<string, Setting> }[];
    views: Record<string, { id: string; when: string }[]>;
  };
}

// Tests run from out/test/unit; the manifest sits three levels up.
const manifest = JSON.parse(readFileSync(resolve(__dirname, '../../../package.json'), 'utf8')) as Manifest;
const settings = Object.assign({}, ...manifest.contributes.configuration.map((g) => g.properties)) as Record<
  string,
  Setting
>;

describe('manifest', () => {
  it('declares the platform facts from spec 7.1', () => {
    assert.equal(manifest.engines.vscode, '^1.91.0');
    assert.deepEqual(manifest.extensionKind, ['workspace']);
    assert.deepEqual(manifest.activationEvents, ['onStartupFinished']);
    assert.equal(manifest.capabilities.untrustedWorkspaces.supported, 'limited');
    assert.deepEqual(manifest.capabilities.untrustedWorkspaces.restrictedConfigurations, ['clippings.server.path']);
    assert.equal(manifest.capabilities.virtualWorkspaces, false);
    assert.deepEqual(manifest.contributes.views['clippings'], [
      { id: 'clippings-view', name: 'TODOs', when: '!clippings-is-empty' },
    ]);
  });

  it('has what vsce and the Marketplace ask for, so packaging never prompts', () => {
    assert.equal(manifest.publisher, 'shmr');
    assert.equal(manifest.license, 'MIT');
    assert.equal(manifest.repository.type, 'git');
    assert.match(manifest.repository.url, /^https:\/\/github\.com\//);
    for (const file of ['README.md', 'LICENSE']) {
      assert.ok(existsSync(resolve(__dirname, '../../..', file)), `extension/${file}`);
    }
  });

  it('declares 73 settings, all window scoped except server.path', () => {
    const keys = Object.keys(settings);
    assert.equal(keys.length, 73);
    for (const key of keys) {
      assert.ok(key.startsWith('clippings.'), key);
      const expected = key === 'clippings.server.path' ? 'machine-overridable' : 'window';
      assert.equal(settings[key]?.scope, expected, key);
    }
    assert.equal((settings['clippings.filtering.builtInExcludes']?.default as string[]).length, 25);
  });

  it('declares the problems setting and one severity enum for both highlight settings', () => {
    const problems = settings['clippings.general.problems'] as Setting & { enum: string[] };
    assert.equal(problems.default, 'none');
    assert.deepEqual(problems.enum, ['none', 'open files', 'workspace']);
    const five = ['error', 'warning', 'information', 'hint', 'none'];
    const custom = settings['clippings.highlights.customHighlight'] as unknown as {
      default: Record<string, Record<string, unknown>>;
      additionalProperties: { properties: Record<string, { enum?: string[]; description?: string }> };
    };
    const fallback = settings['clippings.highlights.defaultHighlight'] as unknown as {
      default: Record<string, unknown>;
      properties: Record<string, { enum?: string[]; description?: string }>;
    };
    assert.deepEqual(custom.additionalProperties.properties['problemSeverity']?.enum, five);
    assert.deepEqual(fallback.properties['problemSeverity'], custom.additionalProperties.properties['problemSeverity']);
    assert.match(custom.additionalProperties.properties['problemSeverity']?.description ?? '', /hint/);
    // No shipped tag carries a severity.
    for (const attrs of Object.values(custom.default)) assert.ok(!('problemSeverity' in attrs));
    assert.deepEqual(fallback.default, {});
  });

  it('declares the scan progress setting after statusBarClickBehaviour', () => {
    const s = settings['clippings.general.showScanningProgress'];
    assert.equal(s?.default, 'status bar');
    assert.deepEqual(s?.enum, ['none', 'status bar', 'notification', 'tree', 'all']);
    assert.equal(s?.markdownEnumDescriptions?.length, 5);
    const group = manifest.contributes.configuration.find((g) => g.title === 'General');
    const general = Object.keys(group?.properties ?? {});
    assert.equal(
      general.indexOf('clippings.general.showScanningProgress'),
      general.indexOf('clippings.general.statusBarClickBehaviour') + 1,
    );
    assert.equal(
      settings['clippings.general.statusBar']?.markdownEnumDescriptions?.[0],
      'Show nothing in the status bar when idle',
    );
  });

  it('declares the two single-button settings, off by default, after the buttons they mirror', () => {
    const group = manifest.contributes.configuration.find((g) => g.title === 'Buttons');
    assert.deepEqual(
      Object.keys(group?.properties ?? {}).map((k) => k.replace('clippings.tree.buttons.', '')),
      ['reveal', 'scanMode', 'viewStyle', 'cycleViewStyle', 'groupByTag', 'groupBySubTag', 'filter', 'refresh',
       'expand', 'toggleExpansion', 'export'],
    );
    assert.deepEqual(settings['clippings.tree.buttons.cycleViewStyle'], {
      default: false,
      markdownDescription:
        'Show a single button in the tree view title bar that cycles the view style (tree, flat, tags only).',
      type: 'boolean',
      scope: 'window',
    });
    assert.deepEqual(settings['clippings.tree.buttons.toggleExpansion'], {
      default: false,
      markdownDescription:
        'Show a single button in the tree view title bar that toggles between expanding and collapsing the whole tree.',
      type: 'boolean',
      scope: 'window',
    });
  });

  it('declares the detection settings with their defaults and schema', () => {
    assert.equal(settings['clippings.regex.commentAware']?.default, false);
    assert.equal(settings['clippings.regex.wholeWord']?.default, false);
    assert.deepEqual(settings['clippings.regex.wholeWordByTag']?.default, {});
    assert.deepEqual(settings['clippings.languages.customPatterns']?.default, []);
    const groups = manifest.contributes.configuration;
    const regex = groups.find((g) => 'clippings.regex.regex' in g.properties);
    for (const key of ['regex.commentAware', 'regex.wholeWord', 'regex.wholeWordByTag']) {
      assert.ok(regex && `clippings.${key}` in regex.properties, `${key} sits in the Regex group`);
    }
    const languages = groups.find((g) => g.title === 'Languages');
    assert.ok(
      languages && 'clippings.languages.customPatterns' in languages.properties,
      'customPatterns sits in the Languages group',
    );
    // Languages comes directly after Regex, and no two groups share an order.
    assert.equal(languages?.order, (regex?.order ?? 0) + 1);
    assert.equal(
      groups.findIndex((g) => g.title === 'Languages'),
      groups.findIndex((g) => g.title === 'Regex') + 1,
    );
    assert.equal(new Set(groups.map((g) => g.order)).size, groups.length);
    const items = (
      settings['clippings.languages.customPatterns'] as {
        items: { additionalProperties: boolean; properties: Record<string, unknown> };
      }
    ).items;
    assert.equal(items.additionalProperties, false);
    assert.deepEqual(Object.keys(items.properties).sort(), [
      'blockComments', 'extensions', 'filenameGlobs', 'filenames', 'languageIds', 'lineComments',
    ]);
  });

  it('declares 40 commands in the Clippings category', () => {
    const commands = manifest.contributes.commands;
    assert.equal(commands.length, 40);
    assert.equal(new Set(commands.map((c) => c.command)).size, 40);
    for (const c of commands) {
      assert.ok(c.command.startsWith('clippings.'), c.command);
      assert.equal(c.category, 'Clippings', c.command);
    }
  });

  it('declares Export Scan Diagnostics for the palette only', () => {
    const id = 'clippings.exportScanDiagnostics';
    assert.deepEqual(
      manifest.contributes.commands.find((c) => c.command === id),
      { command: id, title: 'Export Scan Diagnostics', category: 'Clippings', icon: '$(output)' },
    );
    for (const [menu, items] of Object.entries(manifest.contributes.menus)) {
      assert.ok(!items.some((i) => i.command === id), menu);
    }
  });

  it('declares the cycle and toggle commands with one always-present title button each', () => {
    const ids = ['clippings.cycleViewStyle', 'clippings.toggleTreeExpansion'];
    assert.deepEqual(
      manifest.contributes.commands.filter((c) => ids.includes(c.command)),
      [
        { command: 'clippings.cycleViewStyle', title: 'Cycle View Style', category: 'Clippings',
          icon: '$(list-selection)' },
        { command: 'clippings.toggleTreeExpansion', title: 'Toggle Tree Expansion', category: 'Clippings',
          icon: '$(fold)', enablement: 'clippings-collapsible' },
      ],
    );
    const menus = manifest.contributes.menus;
    assert.deepEqual(
      menus['view/title']?.filter((i) => ids.includes(i.command)),
      [
        { command: 'clippings.cycleViewStyle',
          when: 'view == clippings-view && clippings-show-cycle-view-style-button == true',
          group: 'navigation@4' },
        { command: 'clippings.toggleTreeExpansion',
          when: 'view == clippings-view && clippings-show-toggle-expansion-button == true',
          group: 'navigation@9' },
      ],
    );
    for (const menu of ['view/item/context', 'commandPalette']) {
      assert.deepEqual(menus[menu]?.filter((i) => ids.includes(i.command)), [], menu);
    }
    const icons = manifest.contributes.commands.map((c) => c.icon);
    for (const icon of ['$(list-selection)', '$(fold)']) {
      assert.equal(icons.filter((i) => i === icon).length, 1, `${icon} is used once`);
    }
  });

  it('menus reference declared commands and the clippings view only', () => {
    const declared = new Set(manifest.contributes.commands.map((c) => c.command));
    for (const [menu, items] of Object.entries(manifest.contributes.menus)) {
      for (const item of items) {
        assert.ok(declared.has(item.command), `${menu}: ${item.command}`);
        assert.ok(!item.when?.includes('todo-tree'), `${menu}: ${item.when}`);
        if (menu !== 'commandPalette') assert.match(item.when ?? '', /^view == clippings-view( && |$)/);
      }
    }
  });

  it('guards every disjunct of a menu when clause with the view', () => {
    for (const items of Object.values(manifest.contributes.menus)) {
      for (const item of items) {
        const when = item.when ?? '';
        // An `||` outside parentheses would escape the `view ==` guard.
        let depth = 0;
        for (let i = 0; i < when.length; i++) {
          if (when[i] === '(') depth++;
          if (when[i] === ')') depth--;
          assert.ok(!(depth === 0 && when.startsWith('||', i)), when);
        }
      }
    }
  });
});
