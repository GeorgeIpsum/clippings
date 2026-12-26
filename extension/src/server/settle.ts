// A bound on how long to wait for an answer. Pure.

/**
 * Settles like `work`, or with `'timeout'` after `timeoutMs`. Work that fails
 * after the timeout is ignored.
 */
export async function settleWithin<T>(work: Promise<T>, timeoutMs: number): Promise<T | 'timeout'> {
  work.catch(() => undefined);
  let timer: NodeJS.Timeout | undefined;
  const timeout = new Promise<'timeout'>((resolve) => (timer = setTimeout(() => resolve('timeout'), timeoutMs)));
  try {
    return await Promise.race([work, timeout]);
  } finally {
    clearTimeout(timer);
  }
}
