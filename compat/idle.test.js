// Takes over two minutes, as the timeout cannot be configured.
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { cleanup, rawClient, sleep, startServer } from './harness.js';

after(cleanup);

test('idle connections are closed, active ones are not', async () => {
    const server = await startServer();
    const idle = await (await rawClient(server)).open();
    const active = await (await rawClient(server)).open();
    const pings = setInterval(() => active.send('{"event":"pusher:ping"}'), 30_000);
    const start = Date.now();
    const code = await Promise.race([idle.closed, sleep(140_000)]);
    const seconds = (Date.now() - start) / 1000;
    await sleep(5_000);
    clearInterval(pings);
    assert.equal(code, 4201);
    assert.ok(seconds > 115 && seconds < 130, `closed after ${seconds} s`);
    assert.equal(active.ws.readyState, 1);
});
