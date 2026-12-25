# Cycle view style and toggle tree expansion

Date: 2026-12-25. Extends `2026-09-23-clippings-design.md` (the "main spec"), sections 7.2, 7.5, 7.6 and 11. The main spec's non-goal "no new features beyond todo-tree" is lifted for this work.

Part of the 2026-12-25 epic; `docs/superpowers/plans/2026-12-25-epic-roadmap.md` gives the order. This feature lands first, so the counts below (37 to 39 commands, 65 to 67 settings, 22 to 24 context keys, 4 to 6 new importer keys) are the true numbers at that point; the other six features add to them afterwards.

## 1. Summary

Two commands that each do with one id what today needs two or three state-dependent ids:

- **Cycle View Style** steps tree -> flat -> tags only -> tree.
- **Toggle Tree Expansion** expands the whole tree if it is collapsed, and collapses it if it is expanded.

Each has an optional title bar button with a fixed icon. Both are additions: the three view commands, the expand and collapse pair, their buttons and their settings stay exactly as they are.

### Goals

- One stable command id per action, so a user can bind one key to "next view style" or "flip expansion". Today a keybinding needs three (or two) entries with `when` clauses on `clippings-flat`, `clippings-tags-only` and `clippings-expanded`.
- A view style button that is always present. Today, when `tree.flat` and `tree.tagsOnly` are both true, none of the three view style buttons matches its `when` clause and the title bar has no view style button at all.
- No change for existing users: same buttons, same defaults, same context keys as today.

### Non-goals

- No new view styles and no change to what the three styles show.
- No change to the server, the protocol or the configuration object.
- No default keybindings for these two commands. (Clippings ships none today; the todo-actions spec of the same epic adds the first, for Insert TODO.)
- No "expand to depth N", no per-node expand commands, no "busy" placeholder buttons as in better-todo-tree.
- No removal or deprecation of `showFlatView`, `showTagsOnlyView`, `showTreeView`, `expand` or `collapse`.

## 2. User-visible behaviour

### 2.1 Commands

| Id | Title | Category | Icon | Enablement |
|---|---|---|---|---|
| `clippings.cycleViewStyle` | `Cycle View Style` | `Clippings` | `$(list-selection)` | none |
| `clippings.toggleTreeExpansion` | `Toggle Tree Expansion` | `Clippings` | `$(fold)` | `clippings-collapsible` |

Ids and titles match better-todo-tree's `cycleViewStyle` and `toggleTreeExpansion`, so the names are familiar to people coming from it. Both appear in the command palette with no `when` clause. The manifest goes from 37 to 39 declared commands.

**Cycle View Style** reads the effective view (clicked view state over the `tree.*` settings, main spec 5.12) and writes the next style to workspace storage, exactly as the matching existing command would:

| Effective `flat` | Effective `tagsOnly` | Current style | Runs the equivalent of |
|---|---|---|---|
| false | false | tree | `clippings.showFlatView` (`flat: true, tagsOnly: false`) |
| true | false | flat | `clippings.showTagsOnlyView` (`flat: false, tagsOnly: true`) |
| any | true | tags only | `clippings.showTreeView` (`flat: false, tagsOnly: false`) |

The third row covers `flat: true, tagsOnly: true`, which can only come from settings. The server already renders that as tags only (`view/place.rs` tests `tags_only` first), so the cycle treats it as tags only and moves on to tree.

**Toggle Tree Expansion** reads the effective `expanded` flag and runs the equivalent of `clippings.collapse` when it is true and `clippings.expand` when it is false. That means the same side effects as today (main spec 7.5): the `expanded` view state is persisted, the per-node expansion map is cleared, the epoch bumps and the root refreshes.

The flag is the last whole-tree choice, not a measurement of the tree. If the user collapses the tree and then opens every node by hand, the flag is still false and the toggle expands, which resets the hand-made state. This is the meaning `clippings-expanded` already has for the existing pair of buttons.

Like `expand` and `collapse`, the toggle is disabled when `clippings-collapsible` is false (tags only view with no grouping), where there is nothing to expand.

### 2.2 Settings

Two new settings, in the existing "Buttons" group of the settings UI, after `tree.buttons.viewStyle` and `tree.buttons.expand` respectively:

| Key | Type | Default | Scope | Description |
|---|---|---|---|---|
| `clippings.tree.buttons.cycleViewStyle` | boolean | `false` | window | Show a single button in the tree view title bar that cycles the view style (tree, flat, tags only). |
| `clippings.tree.buttons.toggleExpansion` | boolean | `false` | window | Show a single button in the tree view title bar that toggles between expanding and collapsing the whole tree. |

The rule is **one setting per button, each independent**:

- `tree.buttons.viewStyle` (default true) keeps governing the state-dependent view style button, and only that.
- `tree.buttons.expand` (default true) keeps governing the state-dependent expand/collapse button, and only that.
- The new settings govern the new buttons, and only those.

Turning a new button on does not hide the old one. A user who wants only the new button sets the old setting to false. With both on, both show; that is the user's stated choice, not something the extension second-guesses.

The settings only control the title buttons. The commands are always registered and always in the palette, as with every other `tree.buttons.*` setting.

The manifest goes from 65 to 67 settings. Neither key exists in todo-tree, so both are "new" keys for the importer (section 3.3).

### 2.3 Menus

Two new `view/title` entries. No `view/item/context` entries and no `commandPalette` entries.

```json
{
  "command": "clippings.cycleViewStyle",
  "when": "view == clippings-view && clippings-show-cycle-view-style-button == true",
  "group": "navigation@4"
},
{
  "command": "clippings.toggleTreeExpansion",
  "when": "view == clippings-view && clippings-show-toggle-expansion-button == true",
  "group": "navigation@9"
}
```

Each new button shares its slot number with the old button for the same job (`navigation@4` for view style, `navigation@9` for expansion), so the two sit next to each other when both are on and the rest of the title bar keeps its order. Which of the two comes first inside the slot is VS Code's tie-break and is not specified here.

Neither `when` clause tests view state, so each button is present in every state, including `flat && tagsOnly`. The toggle button is shown greyed out when `clippings-collapsible` is false, through the command's enablement, as the expand and collapse buttons are today.

### 2.4 Context keys

| Key | Value |
|---|---|
| `clippings-show-cycle-view-style-button` | `tree.buttons.cycleViewStyle` |
| `clippings-show-toggle-expansion-button` | `tree.buttons.toggleExpansion` |

Set with the other keys after every configuration change. The total goes from 22 to 24. No existing key changes.

### 2.5 Keybindings

None are contributed. A user binds the commands themselves, for example:

```json
{ "key": "alt+v", "command": "clippings.cycleViewStyle", "when": "focusedView == clippings-view" }
```

## 3. Architecture

### 3.1 Which side does the work

All of it is in the extension host, and all of it is bookkeeping: read five booleans, write one or two to workspace storage, send the configuration. The server already does everything expensive. It receives the new view state in `clippings/configure`, re-renders the view, and reports `clippings/treeChanged` with `[null]`, exactly as it does for the existing commands. No scanning or matching moves to the extension host.

**No protocol change.** No new message, no new field. `tree.buttons` already travels inside the `tree` group of the configuration object and the server's `Tree` struct ignores it, so the two new keys need no change to `crates/clippings-core/src/settings.rs`, `protocol.rs` or `extension/src/protocol.ts`.

### 3.2 Data flow

Cycle: command -> `nextViewStyle(effectiveView(sync.current.tree, viewStateOf(store.snapshot())))` -> `store.setFlags(flags)` -> `sync.push()` -> `clippings/configure` -> server re-render -> `clippings/treeChanged [null]` -> root refetch. The push listeners update the context keys, so the old three-state button moves to its next state as well.

Toggle: command -> read effective `expanded` the same way -> `setExpanded(!expanded)`, the function `commands/expand.ts` already has -> `store.setFlags` -> `resetExpansion(deps, replacesTree(sync.push()))`.

### 3.3 Modules that change

Extension source:

- `extension/src/config/configuration.ts`: add the pure function `nextViewStyle(view: Pick<EffectiveView, 'flat' | 'tagsOnly'>): { flat: boolean; tagsOnly: boolean }` implementing the table in 2.1.
- `extension/src/commands/view.ts`: register `clippings.cycleViewStyle`. It reuses the existing `flags(...)` path, so it cannot drift from the three existing commands.
- `extension/src/commands/expand.ts`: register `clippings.toggleTreeExpansion` on top of the existing `setExpanded`.
- `extension/src/commands/serial.ts` (new, small): `serial(fn)` wraps an async command so each call starts after the previous call of the same wrapper has settled (section 4). Used by both new commands.
- `extension/src/config/clientSettings.ts`: add `cycleViewStyle` and `toggleExpansion` to `Buttons` and to `DEFAULT_BUTTONS`, both false. Rewrite the comment on `DEFAULT_BUTTONS`, since two entries are no longer todo-tree's.
- `extension/src/context/keys.ts`: the two keys in 2.4.
- `extension/src/importer/keys.ts`: add `tree.buttons.cycleViewStyle` and `tree.buttons.toggleExpansion` to `NEW_KEYS` (4 -> 6). `CARRIED_KEYS` stays at 61, so the importer never writes them.
- `extension/package.json`: two commands, two menu entries, two settings.

Documents:

- Main spec 7.2 (two rows in the "New" table), 7.6 (new commands and context keys), 11.2 (two "New behaviour" bullets).
- `README.md` and `extension/README.md` only if they list commands or button settings when this is implemented. Today they do not. If either changes, both change identically (`cmp README.md extension/README.md`).

Nothing changes in `crates/`.

## 4. Edge cases and error handling

- **Rapid repeats.** `store.setFlags` awaits one storage write per key, so a second key press can arrive while `flat` is written and `tagsOnly` is not. Both new commands run through `serial`, and each run reads the state after the previous run finished. Three quick presses of cycle therefore advance three steps and end where they started. Two quick presses of toggle end in the original state, after two resets. A run that throws does not block the next one.
- **Reading state.** The commands compute the effective view from `store.snapshot()` and `sync.current.tree`, not from `sync.current.viewState`, so a view command that has written storage but not yet pushed is still seen.
- **Mixing old and new commands.** They write the same storage keys through the same code, so any order works. The existing commands are not serialised; they set absolute values, so their order does not matter.
- **Settings versus clicked state.** As with the existing commands, the first cycle or toggle writes workspace storage, which then overrides `tree.flat`, `tree.tagsOnly` and `tree.expanded` until `clippings.resetCache`. No new rule.
- **`flat && tagsOnly` from settings.** Treated as tags only (2.1). After one cycle, storage holds `flat: false, tagsOnly: false` and the state is ordinary again.
- **Toggle when not collapsible.** The command is disabled by its enablement clause, in the title bar, the palette and keybindings. If it is invoked anyway through `executeCommand` from another extension, it runs and behaves like `expand` or `collapse` would: the flag flips and the epoch bumps, with no visible effect.
- **View hidden or empty.** Both commands work from the palette while the view is hidden or `clippings-is-empty` is set. The state is stored and applies when the view next renders, as with the existing commands.
- **Server stopped or restarting.** Unchanged from the existing commands: storage is written, and `connection.configure` drops the notification while the server is not running. The stored state still reaches the server, because `ConfigurationSync.push()` records the configuration it read before it tries to send it. A starting server is given that recorded configuration (`sync.current`) twice: in `initializationOptions`, and again in the `clippings/configure` that `connection.ts` sends as soon as the client is running, which covers a push made between the two. So the commands must always call `sync.push()`, never skip it because the server is down. Tests pin both a cycle made before a restart and a cycle made while the restart is under way. The new commands add no error path and show no messages.
- **Invalid setting values.** A non-boolean `tree.buttons.*` value falls back to the default, as `buttons()` already does for every button. For the new keys that means hidden.

## 5. Performance

One command invocation is two or fewer storage writes and one `clippings/configure`, the same as the existing commands. The server's cost is one view rebuild, which is already the cost of a view style change. Two more `setContext` calls happen once at activation; afterwards `ContextKeys.apply` only sends keys whose value changed. Nothing runs on a timer and nothing touches file contents. `serial` holds one promise per command.

## 6. Testing

Unit (`extension/src/test/unit`):

- `configuration.test.ts`: `nextViewStyle` for all four `flat`/`tagsOnly` combinations, and that three applications from any of the three reachable styles return to it.
- New `serial.test.ts`: calls run in order and never overlap; a rejected run does not stop the next; each caller gets its own result.
- `contextKeys.test.ts`: 24 keys; both new keys false by default, true when set; `DEFAULT_BUTTONS` has both false.
- `manifest.test.ts`: 67 settings, 39 commands. New assertions: the two new settings default to false; each new `view/title` entry's `when` is exactly the clause in 2.3; `toggleTreeExpansion` has enablement `clippings-collapsible`.
- `importer.test.ts`: `NEW_KEYS.length` is 6; the existing check that `CLIPPINGS_KEYS` equals the declared settings covers the rest.

Integration (`extension/src/test/integration`):

- `commands.test.ts`: declared count 39, and both commands run in the "every command" sweep.
- `views.test.ts`: from the tree view, `cycleViewStyle` three times gives flat labels, then tags only labels, then the tree again, checked through the same tree hooks the existing view tests use. Firing three cycles without awaiting between them ends on the starting style. A cycled style survives `clippings.restartServer`, both when the cycle finished before the restart and when it is fired together with it.
- `expansion.test.ts`: `toggleTreeExpansion` from collapsed expands every container under a new epoch; again collapses every container under another new epoch.
- `contextKeys.test.ts`: setting `clippings.tree.buttons.cycleViewStyle` to true sets `clippings-show-cycle-view-style-button`; `clippings-flat` and `clippings-tags-only` follow each cycle step.

No Rust tests change. Title bar rendering itself (icons, order) is not testable from the extension host and is checked by hand once: both buttons on, both off, old and new together.

## 7. Decisions

1. **New boolean settings, default false, independent of the old ones.** Rejected: showing the new buttons under the existing `tree.buttons.viewStyle` and `tree.buttons.expand`, which would put duplicate buttons in every existing user's title bar. Rejected: turning the existing settings into enums (`"per state" | "cycle" | "none"`), which breaks their carried name, type and default and the todo-tree importer's one-to-one mapping. Rejected: default true, for the same duplicate-button reason.
2. **The new button does not hide the old one.** Rejected: "cycle on" suppressing the three-state button automatically. One setting per button is easier to explain, and hiding the old button is one more setting away.
3. **Setting names `cycleViewStyle` and `toggleExpansion`.** The first matches the command suffix. The second is shorter than `toggleTreeExpansion` and sits naturally under `tree.buttons.`. Rejected: `viewStyleCycle` / `expandToggle`, which sort next to the old keys but read worse.
4. **Fixed icons `$(list-selection)` and `$(fold)`.** A cycle button's value is that it does not change, and no declared command uses either icon today (a manifest test pins that each is used exactly once). Rejected: `$(unfold)`, the obvious pick for the toggle, because it is already the icon of Ungroup by Tag, a title bar button at `navigation@5` whenever the tree is grouped by tag; the two would be identical buttons four slots apart. `$(fold)` is its mirror image, so the two are related but can be told apart. Rejected: better-todo-tree's `$(list-tree)` and `$(expand-all)`, which are the icons of Show Tree View and Expand Tree and would make two adjacent buttons look identical. Rejected: an icon that shows the current or next state, which needs one command id per state and is what the existing buttons already are.
5. **Same slot numbers as the old buttons (`navigation@4`, `navigation@9`).** Keeps related buttons adjacent and leaves every other button's position alone. Rejected: new slots at the end, which separates the cycle button from the view style button it mirrors.
6. **No context menu entries.** The context menu already offers every target state by name, which is better there than "cycle". Rejected: adding both for symmetry.
7. **No default keybindings.** Clippings contributes none, and any default risks clashing with the user's own. The stable ids are what make binding easy.
8. **Cycle order tree -> flat -> tags only.** Same as the existing buttons and better-todo-tree. Rejected: a setting for the order or a reverse command; not asked for.
9. **Toggle follows the `expanded` flag, not the real state of the nodes.** Consistent with the existing buttons and needs no walk of the tree. Rejected: inspecting loaded nodes to decide, which is ambiguous for a half-expanded tree and cannot see unloaded nodes.
10. **Serialise the two new commands; leave the existing ones as they are.** Relative commands give wrong results when runs interleave; absolute ones do not. Rejected: serialising every view command, a behaviour change outside this feature.
11. **Extension host only; no protocol change.** The work is reading and writing view state the client already owns. Rejected: a server-side `clippings/cycleView` request, which would move client-owned state across the wire for no saving.
12. **`flat && tagsOnly` counts as tags only.** It matches what the server renders. Rejected: treating it as flat (next would be tags only, so the first click would appear to do nothing).
