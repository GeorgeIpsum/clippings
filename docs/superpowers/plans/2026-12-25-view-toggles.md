# Cycle View Style and Toggle Tree Expansion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add two commands with one stable id each, `clippings.cycleViewStyle` (tree -> flat -> tags only -> tree) and `clippings.toggleTreeExpansion` (expand if collapsed, collapse if expanded), each with an optional title bar button that is off by default.

**Architecture:** Everything is in the extension host. Each command reads the effective view (workspace storage over the `tree.*` settings), writes the next view state through the same code the existing view and expand commands use, and pushes the configuration, so the server re-renders exactly as it does today. Both commands run through a small `serial` wrapper so quick repeats never interleave. Two new `tree.buttons.*` settings drive two new context keys, which gate two new `view/title` entries.

**Tech Stack:** TypeScript (strict), esbuild, pnpm, mocha unit tests in plain Node, `@vscode/test-cli` integration tests. No new dependency. No Rust change.

**Spec:** `docs/superpowers/specs/2026-12-25-view-toggles-design.md` (the "feature spec"). It extends `docs/superpowers/specs/2026-09-23-clippings-design.md` (the "main spec"), sections 7.2, 7.5, 7.6 and 11. Read both before starting a task.

## Global Constraints

- **Additions only.** `showFlatView`, `showTagsOnlyView`, `showTreeView`, `expand`, `collapse`, their menu entries, their `when` clauses, `tree.buttons.viewStyle`, `tree.buttons.expand` and all 22 existing context keys stay byte for byte as they are.
- **No change in `crates/`, `crates/clippings-core/src/protocol.rs`, `crates/clippings-core/src/settings.rs` or `extension/src/protocol.ts`.** `tree.buttons` already travels inside the `tree` group and the server's `Tree` struct ignores unknown fields (no `deny_unknown_fields`), so the Rust settings model needs no new field. If you find yourself editing one of these files, stop: the two protocol files are hand-kept mirrors and this feature must not touch either.
- **Exact names.** Commands `clippings.cycleViewStyle` (title `Cycle View Style`, icon `$(list-selection)`) and `clippings.toggleTreeExpansion` (title `Toggle Tree Expansion`, icon `$(fold)`, enablement `clippings-collapsible`), both category `Clippings`. Not `$(unfold)`: that is already the icon of `clippings.ungroupByTag`, a title bar button. Settings `clippings.tree.buttons.cycleViewStyle` and `clippings.tree.buttons.toggleExpansion`, boolean, default `false`, scope `window`. Context keys `clippings-show-cycle-view-style-button` and `clippings-show-toggle-expansion-button`.
- **Counts.** On `main` at `cedca59` the manifest has 37 commands and 65 settings, there are 22 context keys and `NEW_KEYS` has 4 entries. This plan makes them 39, 67, 24 and 6. `CARRIED_KEYS` stays 61. Other plans dated 2026-12-25 may also add settings, commands or keys; if one landed first, add this plan's two to whatever number the tests hold, and do not lower anyone else's.
- **No default keybindings, no `view/item/context` entries, no `commandPalette` entries** for the new commands.
- **Unit tests cannot load `vscode`.** They run under mocha in plain Node from the esbuild output. `commands/view.ts` and `commands/expand.ts` import `vscode` at runtime, so they are tested through integration tests only; `config/configuration.ts`, `config/clientSettings.ts`, `context/keys.ts`, `importer/keys.ts` and the new `commands/serial.ts` are pure and unit tested.
- **Build before testing.** `pnpm -C extension build` bundles the tests into `extension/out/test/`; `test:unit` and `test:integration` run that output. Integration tests also need the debug server: run `pnpm -C extension dev` once.
- **Integration waits use the helpers** in `extension/src/test/integration/helpers.ts` (`waitFor`, `treeBecomes`, `whenIdle`, `setSetting`), never fixed sleeps. Each test restores any setting it changes. A VS Code window opens during a run; do not click or type in it.
- **Style.** No formatter: two-space indents, single quotes, trailing commas, lines under 120 columns. `pnpm -C extension typecheck` must pass before every commit.
- **README.** `README.md` and `extension/README.md` are one document kept as two copies. Neither lists commands or `tree.buttons.*` settings today, so this plan does not change them; Task 4 checks that and runs `cmp README.md extension/README.md`. If you do change one, make the identical change to the other.
- **Commits.** Work on a branch (for example `feat/view-toggles`), not on `main`. One commit per task, with the subject given in the task, a blank line, then your `Co-Authored-By:` trailer, using the heredoc form shown.

## Epic coordination (2026-12-25 batch)

This plan is one of seven written in parallel. `docs/superpowers/plans/2026-12-25-epic-roadmap.md` holds the order, the shared-file hot spots and the running counts. What it fixes for this plan:

- **Order.** First. It touches no Rust and no protocol file and depends on nothing, so it can also be developed in parallel with any other plan; landing it first keeps its absolute counts (39 commands, 67 settings, 24 context keys, 6 `NEW_KEYS`) true as written. No other plan of the batch adds a context key.
- **`crates/` stays untouched.** The workspace-config-file plan keeps a list of setting ids in `crates/clippings-core/src/config_file.rs` (`SETTING_KEYS`) and a generated schema. It lands last and takes this plan's two keys from the manifest itself, so the "No change in `crates/`" constraint above holds without exception.
- **Config file overrides.** Both new buttons are read with `buttons(sync.current)` in `contextValues`, never with `vscode.workspace.getConfiguration`. That is what lets the config file, when it lands, set `tree.buttons.cycleViewStyle` and `tree.buttons.toggleExpansion` for a whole project.
- **Keybindings.** This plan contributes none and must not assert that the manifest has no `keybindings` entry: the todo-actions plan adds the manifest's first one (`clippings.insertTodo`).
- **Shared files.** `extension/package.json`, `manifest.test.ts`, `importer.test.ts`, `commands.test.ts`, `importer/keys.ts` and `config/clientSettings.ts` are edited by most plans of the batch. Later plans add to this plan's numbers; none removes its entries.

## Review Focus

Conditions the feature spec implies that are easy to get wrong. Each has a test in the task named.

1. **An old view command is still writing when cycle fires** (Show Flat View has written `flat` but not pushed). Cycle must step from the style being written, so it reads `store.snapshot()`, not `sync.current.viewState`. Task 3, views test "steps from the style an unfinished Show Flat View is writing".
2. **`tree.flat` and `tree.tagsOnly` both true in settings, nothing clicked.** The view shows tags only; one cycle press must show the tree, not appear to do nothing. Task 2 unit test and Task 3 views test "treats flat and tags only both set in settings as tags only".
3. **Nodes opened by hand after Collapse Tree.** The toggle follows the `expanded` flag: it expands everything, and the next press collapses everything including the hand-opened nodes. Task 3, expansion test "follows the flag, not nodes opened by hand".
4. **Server restart after or during a cycle.** The new style must survive `clippings.restartServer`. A starting server is not given a fresh read of storage: `connection.ts` sends it `sync.current`, the last pushed configuration, in `initializationOptions` and again in a `clippings/configure` once the client is running. `ConfigurationSync.push()` updates that value before it sends, and `connection.configure` silently drops the notification while the server is not running. So the commands must always call `sync.push()`, even when the server is stopped or restarting; never guard the push on `server.running`. Task 3, views tests "a restart keeps the cycled style" and "a cycle fired during a restart still reaches the new server".
5. **New button settings set to a non-boolean, or turned on next to the old ones.** A bad value means hidden; turning a new button on must not change `clippings-show-view-style-button` or `clippings-show-expand-button`. Task 1, context keys unit test "keeps each button under its own setting".

## File Structure

| File | Change | Responsibility |
|---|---|---|
| `extension/package.json` | modify | 2 settings (Task 1), 2 commands and 2 `view/title` entries (Task 3) |
| `extension/src/config/clientSettings.ts` | modify | `Buttons` and `DEFAULT_BUTTONS` gain two keys |
| `extension/src/context/keys.ts` | modify | two new context keys |
| `extension/src/importer/keys.ts` | modify | two new entries in `NEW_KEYS` |
| `extension/src/config/configuration.ts` | modify | pure `nextViewStyle` |
| `extension/src/commands/serial.ts` | create | `serial`, one-at-a-time wrapper for async commands |
| `extension/src/commands/view.ts` | modify | registers `clippings.cycleViewStyle` |
| `extension/src/commands/expand.ts` | modify | registers `clippings.toggleTreeExpansion` |
| `extension/src/test/unit/{manifest,contextKeys,importer,configuration}.test.ts` | modify | counts and new assertions |
| `extension/src/test/unit/serial.test.ts` | create | `serial` behaviour |
| `extension/src/test/integration/{commands,views,expansion,contextKeys}.test.ts` | modify | end-to-end behaviour |
| `docs/superpowers/specs/2026-09-23-clippings-design.md` | modify | section 1 Non-goals, sections 7.2, 7.6, 11.2 |

---

### Task 1: Button settings, context keys and importer keys

Adds the two settings and the two context keys they drive. Nothing reads the keys until Task 3 adds the menu entries, so this task changes nothing a user can see.

**Files:**
- Modify: `extension/package.json` (the `Buttons` configuration group)
- Modify: `extension/src/config/clientSettings.ts`
- Modify: `extension/src/context/keys.ts`
- Modify: `extension/src/importer/keys.ts`
- Test: `extension/src/test/unit/manifest.test.ts`, `extension/src/test/unit/contextKeys.test.ts`, `extension/src/test/unit/importer.test.ts`, `extension/src/test/integration/contextKeys.test.ts`

**Interfaces:**
- Consumes: `buttons(settings: Settings): Buttons` and `contextValues(settings, status): ContextValues`, as they exist.
- Produces: `Buttons.cycleViewStyle: boolean` and `Buttons.toggleExpansion: boolean` (both `false` in `DEFAULT_BUTTONS`); context keys `clippings-show-cycle-view-style-button` and `clippings-show-toggle-expansion-button`, which Task 3's menu entries test.

- [ ] **Step 1: Write the failing unit tests**

`manifest.test.ts`: add `type?: string; markdownDescription?: string` to the `Setting` interface. Rename the settings test to `'declares 67 settings, all window scoped except server.path'` and change its count to `67`. Add:

```ts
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
```

`contextKeys.test.ts`: in `'reflects the default settings'` change the key count to `24` and add

```ts
assert.equal(v['clippings-show-cycle-view-style-button'], false);
assert.equal(v['clippings-show-toggle-expansion-button'], false);
```

Add to the `'context keys'` suite:

```ts
it('keeps each button under its own setting', () => {
  const on = contextValues(settings({ buttons: { cycleViewStyle: true, toggleExpansion: true } }), undefined);
  assert.equal(on['clippings-show-cycle-view-style-button'], true);
  assert.equal(on['clippings-show-toggle-expansion-button'], true);
  assert.equal(on['clippings-show-view-style-button'], true, 'the old button stays');
  assert.equal(on['clippings-show-expand-button'], true, 'the old button stays');

  const only = contextValues(
    settings({ buttons: { viewStyle: false, expand: false, cycleViewStyle: true, toggleExpansion: true } }),
    undefined,
  );
  assert.equal(only['clippings-show-view-style-button'], false);
  assert.equal(only['clippings-show-expand-button'], false);
  assert.equal(only['clippings-show-cycle-view-style-button'], true);

  const bad = contextValues(settings({ buttons: { cycleViewStyle: 'yes', toggleExpansion: 1 } }), undefined);
  assert.equal(bad['clippings-show-cycle-view-style-button'], false);
  assert.equal(bad['clippings-show-toggle-expansion-button'], false);
});
```

In `'client-only settings'`, rename the first test to `'fills missing buttons with the defaults and ignores bad values'` and add

```ts
assert.equal(DEFAULT_BUTTONS.cycleViewStyle, false);
assert.equal(DEFAULT_BUTTONS.toggleExpansion, false);
```

`importer.test.ts`: rename the first test to `'cover exactly the manifest settings: 61 carried and 6 new'`, change `NEW_KEYS.length` to `6`, and add to the second test

```ts
assert.deepEqual(mapSetting('tree.buttons.cycleViewStyle', true), {
  skip: 'todo-tree.tree.buttons.cycleViewStyle has no Clippings equivalent',
});
```

- [ ] **Step 2: Run the unit tests and see them fail**

Run: `pnpm -C extension build && pnpm -C extension test:unit`
Expected: FAIL in `manifest` (`65 !== 67`), `context keys` (`22 !== 24`) and `importer keys` (`4 !== 6`). `pnpm -C extension typecheck` also fails on `DEFAULT_BUTTONS.cycleViewStyle`.

- [ ] **Step 3: Add the two settings to `extension/package.json`**

In the configuration group titled `Buttons`, insert `clippings.tree.buttons.cycleViewStyle` directly after `clippings.tree.buttons.viewStyle`, and `clippings.tree.buttons.toggleExpansion` directly after `clippings.tree.buttons.expand`. Each has the four fields the test pins (`default`, `markdownDescription`, `type`, `scope`), in the same field order as its neighbours. Do not add an `order` field.

- [ ] **Step 4: Extend `Buttons`, `DEFAULT_BUTTONS`, the context keys and `NEW_KEYS`**

- `clientSettings.ts`: add `cycleViewStyle: boolean` and `toggleExpansion: boolean` to `Buttons` and `false` for both in `DEFAULT_BUTTONS`. Replace the comment on `DEFAULT_BUTTONS` with one that says the first nine are todo-tree's defaults and the last two are Clippings' own, off by default. `buttons()` needs no change: it loops over the keys of `DEFAULT_BUTTONS`.
- `context/keys.ts`: add `'clippings-show-cycle-view-style-button': b.cycleViewStyle` and `'clippings-show-toggle-expansion-button': b.toggleExpansion` next to the other `show-*-button` keys.
- `importer/keys.ts`: append `'tree.buttons.cycleViewStyle'` and `'tree.buttons.toggleExpansion'` to `NEW_KEYS`. Leave `CARRIED_KEYS` alone, so `mapSetting` never copies a todo-tree value into them. They are in `CLIPPINGS_KEYS`, so a user who has set either is not offered the import, as for every other Clippings key.

- [ ] **Step 5: Run the unit tests and see them pass**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: typecheck clean, all unit tests passing.

- [ ] **Step 6: Write the integration test**

In `extension/src/test/integration/contextKeys.test.ts`, add after `'follow settings and the server status'`:

```ts
it('follow the single-button settings without moving the old buttons', async () => {
  assert.equal(key('show-cycle-view-style-button'), false);
  assert.equal(key('show-toggle-expansion-button'), false);
  await setSetting('tree.buttons.cycleViewStyle', true);
  await setSetting('tree.buttons.toggleExpansion', true);
  try {
    assert.equal(key('show-cycle-view-style-button'), true);
    assert.equal(key('show-toggle-expansion-button'), true);
    assert.equal(key('show-view-style-button'), true);
    assert.equal(key('show-expand-button'), true);
  } finally {
    await setSetting('tree.buttons.toggleExpansion', undefined);
    await setSetting('tree.buttons.cycleViewStyle', undefined);
  }
  assert.equal(key('show-cycle-view-style-button'), false);
});
```

- [ ] **Step 7: Run the integration suite for context keys**

Run: `pnpm -C extension dev && pnpm -C extension build && pnpm -C extension test:integration --grep "context keys"`
Expected: PASS, 5 passing. (It passes at once because Step 4 is done; to see it fail first, run it with Step 4's `context/keys.ts` change stashed: `undefined !== false`.)

- [ ] **Step 8: Commit**

```bash
git add extension/package.json extension/src/config/clientSettings.ts extension/src/context/keys.ts \
  extension/src/importer/keys.ts extension/src/test/unit/manifest.test.ts \
  extension/src/test/unit/contextKeys.test.ts extension/src/test/unit/importer.test.ts \
  extension/src/test/integration/contextKeys.test.ts
git commit -F - <<'EOF'
feat(extension): settings and context keys for the cycle and toggle buttons

Co-Authored-By: <model attribution>
EOF
```

---

### Task 2: `nextViewStyle` and `serial`

Two pure helpers, unit tested, used by Task 3.

**Files:**
- Modify: `extension/src/config/configuration.ts`
- Create: `extension/src/commands/serial.ts`
- Test: `extension/src/test/unit/configuration.test.ts`
- Create: `extension/src/test/unit/serial.test.ts`

**Interfaces:**
- Consumes: `EffectiveView` from `config/configuration.ts`.
- Produces:
  - `export function nextViewStyle(view: Pick<EffectiveView, 'flat' | 'tagsOnly'>): { flat: boolean; tagsOnly: boolean }` in `config/configuration.ts`.
  - `export function serial<A extends unknown[], R>(fn: (...args: A) => Promise<R>): (...args: A) => Promise<R>` in `commands/serial.ts`. No `vscode` import.

- [ ] **Step 1: Write the failing `nextViewStyle` tests**

Add to `configuration.test.ts` (import `nextViewStyle`):

```ts
describe('next view style', () => {
  const tree = { flat: false, tagsOnly: false };
  const flat = { flat: true, tagsOnly: false };
  const tagsOnly = { flat: false, tagsOnly: true };

  it('steps tree, flat, tags only, tree', () => {
    assert.deepEqual(nextViewStyle(tree), flat);
    assert.deepEqual(nextViewStyle(flat), tagsOnly);
    assert.deepEqual(nextViewStyle(tagsOnly), tree);
  });

  it('treats flat with tags only, which only settings can give, as tags only', () => {
    assert.deepEqual(nextViewStyle({ flat: true, tagsOnly: true }), tree);
  });

  it('returns to the start after three steps', () => {
    for (const start of [tree, flat, tagsOnly]) {
      assert.deepEqual(nextViewStyle(nextViewStyle(nextViewStyle(start))), start);
    }
  });
});
```

- [ ] **Step 2: Write the failing `serial` tests**

Create `extension/src/test/unit/serial.test.ts`:

```ts
import * as assert from 'node:assert/strict';
import { serial } from '../../commands/serial';

const tick = () => new Promise<void>((resolve) => setImmediate(resolve));

describe('serial', () => {
  it('runs calls in order and never lets two overlap', async () => {
    const log: string[] = [];
    const run = serial(async (n: number) => {
      log.push(`start ${n}`);
      await tick();
      log.push(`end ${n}`);
    });
    await Promise.all([run(1), run(2), run(3)]);
    assert.deepEqual(log, ['start 1', 'end 1', 'start 2', 'end 2', 'start 3', 'end 3']);
  });

  it('gives each caller its own result', async () => {
    const run = serial(async (n: number) => (await tick(), n * 2));
    assert.deepEqual(await Promise.all([run(1), run(2), run(3)]), [2, 4, 6]);
  });

  it('runs the next call after one that rejects or throws', async () => {
    let calls = 0;
    const run = serial((mode: 'reject' | 'throw' | 'ok'): Promise<number> => {
      calls += 1;
      if (mode === 'throw') throw new Error('thrown');
      return mode === 'reject' ? Promise.reject(new Error('rejected')) : Promise.resolve(calls);
    });
    const [a, b, c] = [run('reject'), run('throw'), run('ok')];
    await assert.rejects(a, /rejected/);
    await assert.rejects(b, /thrown/);
    assert.equal(await c, 3);
  });

  it('keeps separate wrappers independent', async () => {
    const log: string[] = [];
    const slow = serial(async () => (await tick(), await tick(), void log.push('slow')));
    const fast = serial(async () => void log.push('fast'));
    await Promise.all([slow(), fast()]);
    assert.deepEqual(log, ['fast', 'slow']);
  });
});
```

- [ ] **Step 3: Run the unit tests and see them fail**

Run: `pnpm -C extension build`
Expected: FAIL, esbuild cannot resolve `../../commands/serial` and reports no export `nextViewStyle`.

- [ ] **Step 4: Implement `nextViewStyle` in `extension/src/config/configuration.ts`**

Below `effectiveView`. Test `tagsOnly` first, as `crates/clippings-core/src/view/place.rs` does, then `flat`. Doc comment: the cycle order, and that `flat && tagsOnly` counts as tags only because that is what the server renders.

- [ ] **Step 5: Implement `serial` in `extension/src/commands/serial.ts`**

Keep one `tail` promise per wrapper, starting resolved. Each call chains `fn(...args)` after `tail` with `.then`, returns that promise to the caller, and replaces `tail` with it with the rejection swallowed. Calling `fn` inside `.then` is what turns a synchronous throw into a rejection. Header comment: why it exists (a relative command that reads state, awaits storage writes and then pushes gives wrong results if two runs interleave; feature spec section 4).

- [ ] **Step 6: Run the unit tests and see them pass**

Run: `pnpm -C extension typecheck && pnpm -C extension build && pnpm -C extension test:unit`
Expected: typecheck clean; all passing, including 3 in `next view style` and 4 in `serial`.

- [ ] **Step 7: Commit**

```bash
git add extension/src/config/configuration.ts extension/src/commands/serial.ts \
  extension/src/test/unit/configuration.test.ts extension/src/test/unit/serial.test.ts
git commit -F - <<'EOF'
feat(extension): nextViewStyle and a one-at-a-time wrapper for commands

Co-Authored-By: <model attribution>
EOF
```

---

### Task 3: The two commands and their title buttons

Declares, registers and places the commands. The manifest entries and the registrations go in one task because the "every command" integration test fails on a declared command that is not registered.

**Files:**
- Modify: `extension/package.json` (`contributes.commands`, `contributes.menus["view/title"]`)
- Modify: `extension/src/commands/view.ts`
- Modify: `extension/src/commands/expand.ts`
- Test: `extension/src/test/unit/manifest.test.ts`
- Test: `extension/src/test/integration/commands.test.ts`, `views.test.ts`, `expansion.test.ts`, `contextKeys.test.ts`

**Interfaces:**
- Consumes: `nextViewStyle` and `serial` (Task 2); the context keys (Task 1); and, as they exist, `effectiveView(tree, state): EffectiveView` and `viewStateOf(persisted): ViewState` from `config/configuration.ts`, `store.snapshot(): PersistedViewState`, `sync.current: Settings`, the `flags(value: ViewFlags)` closure in `registerViewCommands`, and the `setExpanded(expanded: boolean): Promise<void>` closure in `registerExpandCommands`.
- Produces: registered commands `clippings.cycleViewStyle` and `clippings.toggleTreeExpansion`, each returning a promise that settles when its own run has written storage and pushed. No change to `ViewDeps`, `ExpandDeps` or `extension.ts`.

- [ ] **Step 1: Write the failing manifest tests**

`manifest.test.ts`: add `icon?: string; enablement?: string` to `Command` and `group?: string` to `MenuItem`. Rename the commands test to `'declares 39 commands in the Clippings category'` and change both `37`s to `39`. Add:

```ts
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
```

The last loop is there because `$(unfold)` is already taken by `clippings.ungroupByTag`. If it fails, another command has the same icon: pick a free one in the feature spec first, do not delete the assertion.

- [ ] **Step 2: Write the failing integration tests**

`commands.test.ts`: rename the first test to `'registers the 39 declared and 3 registration-only commands'` and assert `declared.length` is `39`. In the sweep, after the loop that runs `expand` and `collapse`, add three `await run('clippings.cycleViewStyle')` (back where it started) and two `await run('clippings.toggleTreeExpansion')`.

`views.test.ts`: add `nextEvent` and `setSetting` to the import from `./helpers`, and add a second suite after `'view modes'`. The file already has a module-level `run(...commands)` helper; leave it for the existing suite. The new suite needs to start commands without awaiting them, which `run` cannot do, so declare `exec` at module level, below `run`:

```ts
const exec = (id: string) => vscode.commands.executeCommand(id);
```

Write all three hooks. Unlike `'view modes'`, this suite needs `afterEach`: every test leaves a style in workspace storage (`flat: true`, or `flat: false, tagsOnly: false` after the settings test), and the next test must start from the default tree with nothing stored.

```ts
describe('cycle view style', function () {
  this.timeout(60_000);
  let api: ClippingsApi;
  const style = () => {
    const { flat, tagsOnly } = api.test.viewState();
    return { flat, tagsOnly };
  };
  const reset = async () => {
    await exec('clippings.resetCache');
    await treeBecomes(api, DEFAULT_TREE);
  };

  before(async () => {
    api = await getApi();
    await whenIdle(api);
    await reset();
  });
  afterEach(reset);
  after(reset);

  it('steps tree, flat, tags only and back to the tree', async () => {
    await exec('clippings.cycleViewStyle');
    await treeBecomes(api, FLAT_VIEW);
    assert.deepEqual(style(), { flat: true, tagsOnly: false });
    await exec('clippings.cycleViewStyle');
    await treeBecomes(api, TAGS_ONLY_VIEW);
    assert.deepEqual(style(), { flat: false, tagsOnly: true });
    await exec('clippings.cycleViewStyle');
    await treeBecomes(api, DEFAULT_TREE);
    assert.deepEqual(style(), { flat: false, tagsOnly: false });
  });

  it('ends on the starting style after three presses nobody waited for', async () => {
    await exec('clippings.cycleViewStyle');
    await treeBecomes(api, FLAT_VIEW);
    const refreshed = nextEvent('a root refresh', api.test.tree.onDidChange);
    await Promise.all([1, 2, 3].map(() => exec('clippings.cycleViewStyle')));
    assert.deepEqual(style(), { flat: true, tagsOnly: false });
    await refreshed;
    await treeBecomes(api, FLAT_VIEW);
  });

  it('steps from the style an unfinished Show Flat View is writing', async () => {
    await Promise.all([exec('clippings.showFlatView'), exec('clippings.cycleViewStyle')]);
    assert.deepEqual(style(), { flat: false, tagsOnly: true });
    await treeBecomes(api, TAGS_ONLY_VIEW);
  });

  it('treats flat and tags only both set in settings as tags only', async () => {
    await setSetting('tree.flat', true);
    await setSetting('tree.tagsOnly', true);
    try {
      await treeBecomes(api, TAGS_ONLY_VIEW);
      assert.deepEqual(style(), { flat: undefined, tagsOnly: undefined });
      await exec('clippings.cycleViewStyle');
      assert.deepEqual(style(), { flat: false, tagsOnly: false });
      await treeBecomes(api, DEFAULT_TREE);
    } finally {
      await setSetting('tree.tagsOnly', undefined);
      await setSetting('tree.flat', undefined);
    }
  });

  it('a restart keeps the cycled style', async () => {
    await exec('clippings.cycleViewStyle');
    await treeBecomes(api, FLAT_VIEW);
    await exec('clippings.restartServer');
    await whenIdle(api);
    await treeBecomes(api, FLAT_VIEW);
  });

  it('a cycle fired during a restart still reaches the new server', async () => {
    await Promise.all([exec('clippings.restartServer'), exec('clippings.cycleViewStyle')]);
    assert.deepEqual(style(), { flat: true, tagsOnly: false });
    await whenIdle(api);
    await treeBecomes(api, FLAT_VIEW);
  });
});
```

Why the second test subscribes before the three presses: the tree is already the flat view when they start and is the flat view again when they are done, so `treeBecomes(api, FLAT_VIEW)` alone could pass on the tree from before the presses, and `afterEach` would then run Reset Cache against a server with a rebuild still pending. Each press changes the view mode, the server ORs that into its pending whole-tree flag (`schedule_view` in `crates/clippings-core/src/server/mod.rs`), so at least one root refresh arrives even though the net style is unchanged. Waiting for it, then for the flat view, proves the rendered tree came from after the presses. Any intermediate refresh shows tags only or the tree, never flat, so `treeBecomes` cannot stop early.

Why the last test needs no sleep: the cycle's `sync.push()` runs while the old server is stopping or the new one is starting, so its `clippings/configure` is dropped (`connection.configure` sends only when running) or it lands on the new server; in every ordering the new server ends with `sync.current`, from `initializationOptions` or from the configure that `onClientRunning` sends. If this test fails, the command is skipping the push or reading a stale value; do not add a wait.

Why the third test expects tags only: Show Flat View stores `flat: true` and then waits for the write. `vscode.Memento.update` changes the value `get` returns before its promise resolves, so the cycle, starting next, reads `flat` from storage and steps to tags only; its writes land after Show Flat View's. Reading `sync.current.viewState` instead would still see the tree and end on flat. If this test fails on the pinned VS Code for a timing reason and not because of what the command reads, do not add a sleep: stop and report it.

`expansion.test.ts`: add after `'Collapse Tree collapses every node under a new epoch'` (the tree is collapsed there, and each test below leaves it collapsed).

```ts
it('Toggle Tree Expansion expands a collapsed tree and collapses an expanded one, each under a new epoch', async () => {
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
```

`contextKeys.test.ts`: add after `'follow the view commands'`.

```ts
it('follow each step of the cycle and each toggle', async () => {
  const cycle = () => vscode.commands.executeCommand('clippings.cycleViewStyle');
  await cycle();
  assert.deepEqual([key('flat'), key('tags-only'), key('collapsible')], [true, false, true]);
  await cycle();
  assert.deepEqual([key('flat'), key('tags-only'), key('collapsible')], [false, true, false]);
  await cycle();
  assert.deepEqual([key('flat'), key('tags-only'), key('collapsible')], [false, false, true]);
  await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
  assert.equal(key('expanded'), true);
  await vscode.commands.executeCommand('clippings.toggleTreeExpansion');
  assert.equal(key('expanded'), false);
  await treeBecomes(api, DEFAULT_TREE);
});
```

- [ ] **Step 3: Run and see the failures**

Run: `pnpm -C extension build && pnpm -C extension test:unit`
Expected: FAIL in `manifest`: `37 !== 39` and the new test's `deepEqual` against `[]`.

Run: `pnpm -C extension test:integration --grep "cycle view style"`
Expected: FAIL with `command 'clippings.cycleViewStyle' not found`.

- [ ] **Step 4: Declare the commands and menu entries in `extension/package.json`**

- `contributes.commands`: add the `clippings.cycleViewStyle` object directly after `clippings.showTreeView`, and the `clippings.toggleTreeExpansion` object directly after `clippings.collapse`, with exactly the fields in Step 1's test.
- `contributes.menus["view/title"]`: add the `clippings.cycleViewStyle` entry directly after the `clippings.showTreeView` entry (`navigation@4`), and the `clippings.toggleTreeExpansion` entry directly after the `clippings.collapse` entry (`navigation@9`), with exactly the `when` and `group` in Step 1's test.
- Add nothing to `view/item/context`, `commandPalette` or `keybindings`.

- [ ] **Step 5: Register `clippings.cycleViewStyle` in `extension/src/commands/view.ts`**

One more entry in the `commands` record, wrapped in `serial`. Each run computes `effectiveView(sync.current.tree, viewStateOf(store.snapshot()))`, passes it to `nextViewStyle`, and runs the result through the existing `flags(...)` closure, awaiting it. Read from `store.snapshot()`, not from `sync.current.viewState`. Update the file's header comment to name the cycle command and the feature spec.

- [ ] **Step 6: Register `clippings.toggleTreeExpansion` in `extension/src/commands/expand.ts`**

A third `registerCommand` in the returned array, wrapped in `serial`. Each run reads `expanded` from `effectiveView(deps.sync.current.tree, viewStateOf(deps.store.snapshot()))` and awaits the existing `setExpanded(!expanded)`. Do not check `clippings-collapsible` in code; the manifest's enablement does that for the UI. Update the header comment.

- [ ] **Step 7: Run everything**

Run: `pnpm -C extension test`
Expected: typecheck clean; unit, script, integration and path form suites all passing. In the integration output: `every command` 2 passing, `cycle view style` 6 passing, `expand and collapse` 8 passing, `context keys` 6 passing.

- [ ] **Step 8: Check the title bar by hand**

Title bar icons and their order cannot be read from the extension host. Open the repository in VS Code, press F5 (the "Run Extension" launch configuration), open the TODOs view and check:

1. Defaults: the title bar is as before; neither new button shows.
2. `clippings.tree.buttons.cycleViewStyle` and `clippings.tree.buttons.toggleExpansion` on: a `list-selection` button sits next to the view style button and a `fold` button next to expand/collapse; each press of the first steps tree, flat, tags only; the second flips expansion. Then run **Clippings: Group by Tag**: the Ungroup by Tag button (`unfold`) and the toggle button (`fold`) must be two different icons.
3. Old settings `tree.buttons.viewStyle` and `tree.buttons.expand` off, new ones on: only the new buttons show.
4. `clippings.tree.flat` and `clippings.tree.tagsOnly` both true in settings, after **Clippings: Reset Cache**: the cycle button is still there, and one press shows the tree.
5. Tags only view, not grouped: the toggle button is greyed out.
6. Both commands appear in the command palette as `Clippings: Cycle View Style` and `Clippings: Toggle Tree Expansion`.

Put the result of each check in the commit body. If you cannot open a VS Code window, say so there and leave the checks to the reviewer.

- [ ] **Step 9: Commit**

```bash
git add extension/package.json extension/src/commands/view.ts extension/src/commands/expand.ts \
  extension/src/test/unit/manifest.test.ts extension/src/test/integration/commands.test.ts \
  extension/src/test/integration/views.test.ts extension/src/test/integration/expansion.test.ts \
  extension/src/test/integration/contextKeys.test.ts
git commit -F - <<'EOF'
feat(extension): Cycle View Style and Toggle Tree Expansion

<the six hand checks and their results>

Co-Authored-By: <model attribution>
EOF
```

---

### Task 4: Record the feature in the main spec

**Files:**
- Modify: `docs/superpowers/specs/2026-09-23-clippings-design.md` (section 1 Non-goals, sections 7.2, 7.6, 11.2)
- Check only: `README.md`, `extension/README.md`

**Interfaces:**
- Consumes: the names fixed in Global Constraints.
- Produces: nothing other tasks use.

- [ ] **Step 1: Section 7.2, the "New" table**

Add two rows after `trace.server`:

```markdown
| `tree.buttons.cycleViewStyle` | boolean | `false` | show one title bar button that cycles the view style (tree, flat, tags only) |
| `tree.buttons.toggleExpansion` | boolean | `false` | show one title bar button that expands a collapsed tree and collapses an expanded one |
```

In the paragraph under the "Dropped" table that says where the new settings sit in the settings UI, add: the two button settings sit in the Buttons group, after `tree.buttons.viewStyle` and `tree.buttons.expand`. Each `tree.buttons.*` setting governs one button and only that one.

- [ ] **Step 2: Section 7.6**

- Extend the "New commands:" line with `clippings.cycleViewStyle` and `clippings.toggleTreeExpansion`, and add a paragraph after it: what each does (the table in feature spec 2.1 in one sentence each), that the toggle follows the `expanded` flag and is disabled when `clippings-collapsible` is false, that each has one `view/title` entry in the same slot as the button it mirrors (`navigation@4`, `navigation@9`) whose `when` clause tests only its own `show` key, that neither has a context menu entry or a keybinding, and that both are serialised so quick repeats do not interleave. End with a pointer to `2026-12-25-view-toggles-design.md`.
- Add one row to the context key table, after the row for the other `show` keys:

```markdown
| `clippings-show-cycle-view-style-button`, `clippings-show-toggle-expansion-button` | `tree.buttons.cycleViewStyle`, `tree.buttons.toggleExpansion` |
```

- Do not edit the sentence "That covers the 34 declared commands and the three registration-only commands" in the first paragraph of 7.6. It counts the commands carried from todo-tree and stays true: 34 carried, 3 new before this plan, 2 from this plan, 39 declared.

- [ ] **Step 3: Section 11.2, "New behaviour", and the Non-goals bullet**

Add two bullets after "Own icon artwork":

```markdown
- **Cycle View Style.** One command, `clippings.cycleViewStyle`, steps tree, flat, tags only, with an optional title bar button (`tree.buttons.cycleViewStyle`) that is present in every view state. todo-tree has three state-dependent commands and no button when `tree.flat` and `tree.tagsOnly` are both set.
- **Toggle Tree Expansion.** One command, `clippings.toggleTreeExpansion`, expands a collapsed tree and collapses an expanded one, with an optional title bar button (`tree.buttons.toggleExpansion`).
```

Then section 1, Non-goals. The bullet to amend reads, on `main` at `cedca59`:

```markdown
- New features from todo-tree's issue tracker, such as git-diff-scoped views. Clippings adds exactly two features over todo-tree: the built-in never-index list (section 5.3) and file watching (section 5.10).
```

Find it with `grep -n "New features from todo-tree's issue tracker" docs/superpowers/specs/2026-09-23-clippings-design.md`. If it still reads exactly like that, no other 2026-12-25 plan has amended it, so replace it with:

```markdown
- New features from todo-tree's issue tracker, such as git-diff-scoped views (lifted for the 2026-12-25 feature specs; see section 11.2). The original design added exactly two features over todo-tree: the built-in never-index list (section 5.3) and file watching (section 5.10).
```

If another plan has already changed the bullet, leave its wording, and only make sure that no sentence still says Clippings adds "exactly two" features in the present tense.

- [ ] **Step 4: Check the spec against the code and the READMEs against each other**

Run: `grep -c "cycleViewStyle\|toggleTreeExpansion\|toggleExpansion" docs/superpowers/specs/2026-09-23-clippings-design.md`
Expected: 5 or more.

Run: `grep -n "Clippings adds exactly two features" docs/superpowers/specs/2026-09-23-clippings-design.md`
Expected: no output.

Run: `grep -nE "tree\.buttons|clippings\.(expand|collapse|show(Flat|TagsOnly|Tree)View)" README.md extension/README.md`
Expected: no output. The READMEs list neither commands nor button settings, so they do not change (feature spec 3.3). If there is output, add the two new commands or settings beside what it found, identically in both files.

Run: `cmp README.md extension/README.md`
Expected: no output, exit status 0.

- [ ] **Step 5: Commit**

```bash
git add docs/superpowers/specs/2026-09-23-clippings-design.md
git commit -F - <<'EOF'
docs(spec): record Cycle View Style and Toggle Tree Expansion

Co-Authored-By: <model attribution>
EOF
```
