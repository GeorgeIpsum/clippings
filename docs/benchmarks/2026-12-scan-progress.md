# Scan progress benchmark: 2026-12-25

Checks that counting files and sending progress does not slow a full scan
(`docs/superpowers/specs/2026-12-25-scan-progress-design.md` section 6).
Manual, not a CI step.

**Result: pass.** Every new figure is within the tolerance of spec section 6
against a build of the base commit, and the CLI stays within 1.25x ripgrep. The
server was measured on tilliX default instead of tilliX full, see
[Server first tree](#server-first-tree).
The machine was busy, so read [Noise](#noise) before quoting a single number.

## Machine

- CPU: Apple M4 Pro, 14 cores (`sysctl -n machdep.cpu.brand_string hw.ncpu`)
- OS: macOS (Darwin 24.6.0)
- rustc/cargo: 1.96.1
- ripgrep: 15.1.0
- Base commit: `b2ec4200eae0baa7c3ca0037148ab333f33617ea`, the commit the scan
  progress work started from
- Load average during the runs: 15 to 40, from other builds and scans on the
  same machine

## Sets

| Set             | What                                                      | Files (`rg --files`) |
| --------------- | --------------------------------------------------------- | -------------------: |
| synthetic       | two `memprofile.py generate ... files100k` trees, one root | 200,000              |
| tilliX default  | `~/tilli/tilliX`, default filters                          | 2,006                |
| tilliX full     | the same with the wide flags of `2026-09-core.md`          | 69,894               |

tilliX full has grown from the 10,560 files of `2026-09-core.md`, so its times
do not compare with that document's.

## Commands

```bash
SCRATCH=$(mktemp -d)
BASE=b2ec4200eae0baa7c3ca0037148ab333f33617ea
OLD=target/bench/baseline
mkdir -p "$OLD" && git archive "$BASE" | tar -x -C "$OLD"
cargo build --release --locked --manifest-path "$OLD/Cargo.toml" -p clippings
cargo build --release --locked -p clippings
python3 scripts/memprofile.py generate "$SCRATCH/syn/a" files100k
python3 scripts/memprofile.py generate "$SCRATCH/syn/b" files100k
```

CLI, for `BIN` in `$OLD/target/release/clippings` and
`target/release/clippings`, with `T`, `R`, `tags.json`, `wide.json` and the two
ripgrep commands for tilliX as in `2026-09-core.md`:

```bash
$BIN scan --json "$SCRATCH/syn"
$BIN scan --json --config target/bench/tags.json "$T"
$BIN scan --json --hidden --no-ignore --config target/bench/wide.json "$T"
rg -c --max-columns=1000 -e "$R" "$SCRATCH/syn"
```

Server, for `ROOT` in `$SCRATCH/syn` and `~/tilli/tilliX` (default filters):

```bash
python3 "$OLD/scripts/memprofile.py" --json old.json first-tree --runs 5 "$ROOT"
python3 scripts/memprofile.py --json none.json first-tree --runs 5 --progress none "$ROOT"
python3 scripts/memprofile.py --json all.json first-tree --runs 5 --progress all "$ROOT"
```

`clippings scan` pays the per-file counters but is never sampled. The server
also runs the 100 ms timer, the sampling and the messages.

## Method

- **CLI:** each command is a fresh process timed with `time.perf_counter()`,
  as in `2026-09-core.md`. Two untimed warm-up runs, then three rounds of 11
  runs. Within a round the baseline, the new build and ripgrep take turns run
  by run.
- **Server:** three rounds. Each round runs the baseline, `none` and `all` in
  that order, five servers each. The figure is `first_tree_ms`, which includes
  a fixed 300 ms wait.
- **Gate:** a configuration's figure is the middle of its three round medians.
  It passes when it is no more than 3% above the baseline's figure, or no
  higher than the baseline's highest round median, whichever allows more.

## CLI scan time

Medians per round, in ms.

| Set            | Build     | Round 1 | Round 2 | Round 3 | Figure |
| -------------- | --------- | ------: | ------: | ------: | -----: |
| synthetic      | baseline  | 8147.9  | 8221.8  | 7918.4  | 8147.9 |
| synthetic      | new       | 8216.3  | 8016.4  | 8486.1  | 8216.3 |
| synthetic      | ripgrep   | 6666.2  | 6872.8  | 8453.1  | 6872.8 |
| tilliX default | baseline  | 45.3    | 89.4    | 42.7    | 45.3   |
| tilliX default | new       | 40.5    | 71.2    | 39.9    | 40.5   |
| tilliX default | ripgrep   | 37.6    | 65.9    | 32.8    | 37.6   |
| tilliX full    | baseline  | 1895.3  | 2283.5  | 2129.8  | 2129.8 |
| tilliX full    | new       | 1876.3  | 2343.0  | 1958.7  | 1958.7 |
| tilliX full    | ripgrep   | 2216.2  | 2306.1  | 1845.8  | 2216.2 |

| Set            | Baseline + 3% | Top of spread | Limit  | New    | Change | Gate | New / ripgrep |
| -------------- | ------------: | ------------: | -----: | -----: | -----: | ---- | ------------: |
| synthetic      | 8392.3        | 8221.8        | 8392.3 | 8216.3 | +0.8%  | pass | 1.20x         |
| tilliX default | 46.7          | 89.4          | 89.4   | 40.5   | -10.6% | pass | 1.08x         |
| tilliX full    | 2193.7        | 2283.5        | 2283.5 | 1958.7 | -8.0%  | pass | 0.88x         |

## Server first tree

Medians per round, in ms.

| Set       | Configuration | Round 1 | Round 2 | Round 3 | Figure |
| --------- | ------------- | ------: | ------: | ------: | -----: |
| synthetic | baseline      | 8927.2  | 7199.5  | 9746.7  | 8927.2 |
| synthetic | new, `none`   | 8460.7  | 8286.2  | 8895.2  | 8460.7 |
| synthetic | new, `all`    | 9238.5  | 7952.8  | 8908.5  | 8908.5 |
| tilliX    | baseline      | 391.9   | 329.9   | 331.1   | 331.1  |
| tilliX    | new, `none`   | 381.8   | 335.6   | 344.2   | 344.2  |
| tilliX    | new, `all`    | 387.7   | 381.2   | 328.8   | 381.2  |

| Set       | Configuration | Baseline + 3% | Top of spread | Limit  | New    | Change | Gate |
| --------- | ------------- | ------------: | ------------: | -----: | -----: | -----: | ---- |
| synthetic | `none`        | 9195.0        | 9746.7        | 9746.7 | 8460.7 | -5.2%  | pass |
| synthetic | `all`         | 9195.0        | 9746.7        | 9746.7 | 8908.5 | -0.2%  | pass |
| tilliX    | `none`        | 341.0         | 391.9         | 391.9  | 344.2  | +4.0%  | pass |
| tilliX    | `all`         | 341.0         | 391.9         | 391.9  | 381.2  | +15.1% | pass |

The tilliX rows are the default set, not the tilliX full set that spec section 6
names, because the server has no setting that turns ignore files off. Without
the fixed 300 ms wait that scan takes roughly 25 to 90 ms, so it normally ends
before the first 100 ms progress tick and sends no progress messages. Only the
synthetic set measures the sampling and message cost of `all`. A separate count
with `all` gave no `clippings/scanProgress` messages in any of 40 tilliX scans,
and 82 to 88 in each of three synthetic scans.

## Noise

The two tilliX server figures pass only on the baseline's own spread. Single
runs of every configuration, the baseline included, fall near either 330 ms or
390 ms, so a median of five jumps between the two. A longer series settles it:
40 runs of each configuration, taking turns run by run, in ms.

| Configuration | Min   | Lower quartile | Median | Upper quartile | Max   |
| ------------- | ----: | -------------: | -----: | -------------: | ----: |
| baseline      | 323.3 | 332.2          | 339.5  | 386.2          | 416.3 |
| new, `none`   | 323.2 | 330.3          | 336.1  | 378.8          | 527.0 |
| new, `all`    | 324.6 | 330.0          | 336.6  | 366.5          | 419.2 |

The same check for the CLI on tilliX full, 20 runs of each build taking turns,
gives a median of 2.18 s wall and 8.57 s CPU for the baseline, and 2.16 s wall
and 8.38 s CPU for the new build.

The server series shows that the new build starts no slower on a short scan. It
says nothing about the cost of sampling, which such a scan never reaches.

These series were added after the gate runs and are not part of the gate. No
measurement here shows a slowdown, but with this much load a difference of a
few percent on the synthetic set would not be visible.

## Smoke test

`scripts/smoke-tillix.py --root` on a `files10k` tree, each build with its own
copy of the script: both exit 0, with equal counts (6,000 todos in 2,000 files)
and no rescan from `node_modules` events. The first tree took 974 ms on the
baseline and 715 ms on the new build, one run each. It was not run on tilliX,
because the script edits files there for a moment.

## Result vs spec section 6

Pass: the CLI scan time, and the server's first-tree time with progress `none`
and with `all`, are within the stated tolerance of the baseline on every set
measured, and the 1.25x ripgrep target holds. For the timer, the sampling and
the messages, the evidence is the synthetic `all` row alone. The server was not
measured on tilliX full, which spec section 6 asks for. The counters stay
shared; the thread-local batching fallback was not needed.
