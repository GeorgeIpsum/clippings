# Detection benchmark: 2026-12-25

Cold scan times of the tilliX monorepo with `--whole-word` and
`--comment-aware`, against the regex mode (no flag). Manual, not a CI step.

**These numbers were taken on a heavily loaded machine** (load average 22 to
35 on 14 cores, other builds running). Each configuration was timed once. The
absolute wall times are not comparable with other documents, and the wall
ratios carry several percent of noise. Measure again on an idle machine before
relying on them. User CPU time is given next to wall time because it is less
sensitive to load.

**The timed commit is `18f9b69`, not the final code.** Later commits on the
branch changed scan code, and the scans were not timed again:

- `227dd8f`: the whole-word check at a match stays on its line.
- `bba2094`: the comment lexer goes on behind markers that are probably not
  comments, and SQL, Terraform and `.m` files know more comment kinds. This can
  also change the comment-aware todo counts below.
- `5655f82`: navigation in an open document only; a cold scan does not run it.

## Machine

- CPU: Apple M4 Pro, 14 cores (`sysctl -n machdep.cpu.brand_string hw.ncpu`)
- OS: macOS 15.7.4 (Darwin 24.6.0)
- rustc/cargo: 1.96.1
- clippings: 0.1.1, built from commit `18f9b69` (`cargo build --release`); the
  "base" rows from `b2ec420`
- Benchmark repo: `~/tilli/tilliX` at `7cce69e53` (read-only; not modified).
  It has grown since `2026-09-core.md`, so counts and times differ from there.

## Commands

Configuration files, written to `target/bench/` (not committed). `tags.json`
and `wide.json` are those of `2026-09-core.md`; `wide-main.json` is `wide.json`
without the agent worktrees, which are near-copies of the same repository.

`target/bench/tags.json`:

```json
{"tags":["BUG","HACK","FIXME","TODO","XXX","[ ]","QUESTION"]}
```

`target/bench/wide.json`:

```json
{"tags":["BUG","HACK","FIXME","TODO","XXX","[ ]","QUESTION"],"builtInExcludes":[".git","node_modules",".turbo",".next"],"excludeGlobs":[]}
```

`target/bench/wide-main.json`:

```json
{"tags":["BUG","HACK","FIXME","TODO","XXX","[ ]","QUESTION"],"builtInExcludes":[".git","node_modules",".turbo",".next"],"excludeGlobs":["**/.claude/worktrees/**"]}
```

The timed commands; `MODE` is empty, `--whole-word` or `--comment-aware`:

```bash
cargo build --release
T=~/tilli/tilliX
MODE=--comment-aware
# default
target/release/clippings scan --json $MODE --config target/bench/tags.json "$T"
# wide, without worktrees
target/release/clippings scan --json $MODE --hidden --no-ignore --config target/bench/wide-main.json "$T"
# wide
target/release/clippings scan --json $MODE --hidden --no-ignore --config target/bench/wide.json "$T"
```

In zsh write `$=MODE`. Todo counts: pipe a command into

```bash
python3 -c 'import json,sys; d=json.load(sys.stdin); print(sum(len(f["todos"]) for f in d["files"]), "in", len(d["files"]), "files")'
```

Files per set, by `rg --files` with the flags and exclusions of the set:
default 2,006; wide without worktrees 5,510; wide 69,894.

## Method

As in `2026-09-core.md`: a Python script starts each command as a fresh
process and times it from before `subprocess.run` to after it returns, 2
untimed warm-up runs and then 15 timed runs per command, median reported. The
page cache stays warm. Two differences: there is one round, not two, and the
15 runs of the modes of one set are interleaved (one run of each mode in
turn), so that a change in load hits all modes alike. User CPU is the
`ru_utime` of the child process, summed over its threads.

The "base" rows are the binary from before the detection work (commit
`b2ec420`), run as a control for the defaults.

## Results

| Set                    | Mode            | Wall median (ms) | Ratio to regex | Min/max (ms)    | User CPU median (ms) | Ratio to regex | Todos            |
| ---------------------- | --------------- | ---------------: | -------------: | --------------- | -------------------: | -------------: | ---------------- |
| default                | base            |             39.1 |           1.07 | 30.9 / 53.2     |                 25.9 |           1.00 | 737 in 88        |
| default                | regex (no flag) |             36.4 |           1.00 | 28.5 / 49.3     |                 25.9 |           1.00 | 737 in 88        |
| default                | whole-word      |             35.0 |           0.96 | 32.2 / 49.5     |                 26.9 |           1.04 | 737 in 88        |
| default                | comment-aware   |             35.5 |           0.98 | 31.3 / 72.5     |                 27.2 |           1.05 | 719 in 81        |
| wide without worktrees | base            |             68.9 |           0.88 | 59.7 / 116.4    |                 61.2 |           0.98 | 3,154 in 160     |
| wide without worktrees | regex (no flag) |             78.2 |           1.00 | 66.9 / 122.2    |                 62.6 |           1.00 | 3,154 in 160     |
| wide without worktrees | whole-word      |             81.2 |           1.04 | 59.2 / 108.3    |                 63.7 |           1.02 | 3,154 in 160     |
| wide without worktrees | comment-aware   |             82.3 |           1.05 | 59.4 / 133.8    |                 81.1 |           1.30 | 3,124 in 153     |
| wide                   | base            |          4,329.7 |           1.03 | 3,742.7 / 7,489.6 |              608.5 |           0.97 | 18,047 in 2,227  |
| wide                   | regex (no flag) |          4,200.8 |           1.00 | 3,455.1 / 5,689.3 |              626.2 |           1.00 | 18,047 in 2,227  |
| wide                   | whole-word      |          4,281.7 |           1.02 | 3,162.0 / 6,051.1 |              644.4 |           1.03 | 18,047 in 2,227  |
| wide                   | comment-aware   |          4,166.1 |           0.99 | 3,686.0 / 5,538.2 |              662.6 |           1.06 | 17,676 in 2,099  |

Load average (1 minute): 24.6 before the first set, 34.2 between the wide set
and the wide set without worktrees, 34.6 at the end.

## Result vs the targets (detection spec section 5)

- **`--comment-aware` within 1.10x of the regex mode, every scan set**: met in
  wall time on this run: 0.98x, 1.05x and 0.99x. On the wide set without
  worktrees it uses 1.30x the user CPU; see the notes.
- **Defaults run nothing new**: the no-flag scan uses the user CPU time of the
  base binary to within 3% on every set, with the same todo counts. Its wall
  medians cannot be held against the September figures: the repository is
  larger and the machine was loaded.
- **`tests/perf.rs`**: `decorations_for_a_50k_line_buffer_under_20ms` passes
  (0.7 ms). `view_rebuild_and_diff_with_10k_todos_under_15ms` **fails under
  this load**: 18.7 ms, and 18.2 ms for the base commit run just before it. On
  a less loaded machine the base commit measured 14.0 to 14.8 ms, so that test
  is at its limit without the detection work.

## Notes

### Whole-word on long non-ASCII lines

The first measurement for this document missed the target: 1.11x to 1.21x
wall time on the wide set without worktrees. Whole-word matching, which
comment-aware detection implies, put a Unicode `\b` into the main regex. The
regex engine's fast DFA cannot decide a Unicode `\b` next to a non-ASCII byte
and hands over to a much slower engine. That is invisible on short lines, but
minified bundles and source maps are one line: `vendor/xlsx/dist/xlsx.full.min.map`
(one 904 KB file, 71 non-ASCII bytes) went from 5.1 ms to 35.8 ms of user CPU.

The main regex now has no `\b` from a tag. Each match it finds is checked at
its start against the pattern with the boundaries, with the same Unicode
meaning. On that file user CPU is now 5.7 ms in regex mode, 6.6 ms with
`--whole-word` and 7.1 ms with `--comment-aware`. The ignored test
`whole_word_on_a_long_non_ascii_line_within_twice_the_regex_time` in
`tests/perf.rs` guards it: on its 781 KB line whole-word took 137 ms before
the change and 6 to 10 ms after, against 7 to 8 ms in regex mode.

The check at a match stays on its line, as the search does. In the binary
timed above it did not: with a custom regex whose tail could cross a line
break, such as `//\s*($TAGS)[^x]*`, going to the next todo read the rest of the
file for every match. On 4,000 todo lines that took 561 ms, and takes 0.9 ms
since the fix (`227dd8f`), against 0.5 ms without whole-word. The scans above
use the default regex, which has no such tail, and were not timed again.

A long line with more than 16 rejected candidates in a row (`// TODOS`,
`#BUGGY`) still falls back to the regex with `\b`. A custom regex that needs
look-around keeps `\b` in the search too.

### Where comment-aware detection spends its time

The extra 18 ms of user CPU on the wide set without worktrees come from a few
generated JavaScript files of about 1 MB. A file that holds a tag and a block
opener is lexed from its start to the last line with a tag, to know which
lines start inside a block comment. Timed alone, `vendor/xlsx` goes from 8.5 to
15.2 ms of user CPU and a Storybook build from 8.0 to 18.0 ms, which is nearly
all of it. The files are scanned on different threads, so little of this shows
in wall time.

### What the comment-aware count drops and adds

Counts of the timed commit, `18f9b69`.

| Set                    | Regex  | Dropped | Added | Comment-aware |
| ---------------------- | -----: | ------: | ----: | ------------: |
| default                |    737 |      19 |     1 |           719 |
| wide without worktrees |  3,154 |      35 |     5 |         3,124 |
| wide                   | 18,047 |     415 |    44 |        17,676 |

- Dropped, read line by line for the wide set without worktrees: 10 `// TODO`
  lines in fenced code blocks of Markdown files and one `// FIXME:` in Markdown
  prose, where `//` is not a comment leader; 21 tags after a second leader
  inside a comment, mostly commented-out code with its own comment
  (`// tenantUsers: true, // TODO: re-enable`), where the tag is not the first
  token; and 3 code lines that start with a tag (`TODO:[], xmlns: ""`). The 19
  of the default set are among them.
- Added: tags on continuation lines of block comments (` * TODO: ...`), which
  the default regex does not match.
- `--whole-word` alone changes nothing here: where the default regex looks,
  this repository has no tag inside a longer word.
