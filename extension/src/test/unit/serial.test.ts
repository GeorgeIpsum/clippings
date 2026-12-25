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
