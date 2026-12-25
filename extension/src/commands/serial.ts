// One-at-a-time wrapper for async commands (view-toggles spec, section 4).
// A relative command reads the view state, awaits one storage write per key
// and then pushes the configuration. If two runs interleave, the second reads
// a half-written state and the result is wrong. Wrapped in `serial`, each run
// starts only after the previous one has settled, so it reads what that run
// left behind.

/**
 * Wraps `fn` so its calls run in the order they were made and never overlap.
 * Each caller gets the result of its own call. A call that rejects or throws
 * does not block the ones after it. Every wrapper has its own queue.
 */
export function serial<A extends unknown[], R>(fn: (...args: A) => Promise<R>): (...args: A) => Promise<R> {
  let tail: Promise<unknown> = Promise.resolve();
  return (...args: A): Promise<R> => {
    // Calling `fn` inside `then` turns a synchronous throw into a rejection.
    const run = tail.then(() => fn(...args));
    tail = run.catch(() => undefined);
    return run;
  };
}
