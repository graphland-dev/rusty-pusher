// The debugger page and its API. These do not exist in soketi.
import { test, after, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { TARGET, cleanup, startServer, newClient, connected, once, backend, until } from './harness.js';

afterEach(cleanup);
after(() => setTimeout(() => process.exit(), 500).unref());
const skip = TARGET === 'soketi';

const call = async (server, path, password, options = {}) => {
    const headers = password === undefined ? {} : { 'X-Debugger-Password': encodeURIComponent(password) };
    const response = await fetch(`http://127.0.0.1:${server.port}/debugger${path}`, { ...options, headers });
    const text = await response.text();
    return { status: response.status, headers: response.headers, text, json: () => JSON.parse(text) };
};

test('the debugger is off by default', { skip }, async () => {
    const server = await startServer();
    for (const path of ['', '/app.js', '/api/log', '/api/apps']) assert.equal((await call(server, path, '')).status, 404, path);
});

test('the debugger needs its password', { skip }, async () => {
    const server = await startServer({ DEBUGGER_ENABLED: true, DEBUGGER_PASSWORD: 'pass wörd' });
    assert.equal((await call(server, '/api/apps', 'pass wörd')).status, 200);
    for (const path of ['/api/log', '/api/apps', '/api/channels?app=app-id', '/api/members?app=app-id&channel=presence-a']) {
        for (const password of [undefined, '', 'wrong', 'pass w']) assert.equal((await call(server, path, password)).status, 401, path);
    }
    assert.equal((await call(server, '/api/events', 'wrong', { method: 'POST', body: '{}' })).status, 401);
    // The preflight of another website has to fail.
    assert.equal((await call(server, '/api/events', undefined, { method: 'OPTIONS' })).status, 401);

    const page = await call(server, '');
    assert.equal(page.status, 200);
    assert.match(page.headers.get('content-security-policy'), /default-src 'none'; script-src 'self';/);
    assert.ok(!page.text.includes('pass w'));
    assert.ok(!server.log().includes('pass w'));
});

test('a password is made up when there is none', { skip }, async () => {
    const server = await startServer({ DEBUGGER_ENABLED: true });
    const [, password] = await until(() => server.log().match(/password for the debugger is (\w{32})/));
    assert.equal((await call(server, '/api/apps', password)).status, 200);
    assert.equal((await call(server, '/api/apps', '')).status, 401);
});

test('the debugger shows what happens and sends events', { skip }, async () => {
    const server = await startServer({ DEBUGGER_ENABLED: true, DEBUGGER_PASSWORD: 'pw' });
    const client = newClient(server, { user: { user_id: '7', user_info: { name: 'Ada' } } });
    await connected(client);
    const channel = client.subscribe('presence-room');
    await once(channel, 'pusher:subscription_succeeded');
    channel.trigger('client-hi', { n: 1 });
    await backend(server).trigger('presence-room', 'news', { n: 2 });

    const get = async path => (await call(server, path, 'pw')).json();
    const log = await until(async () => {
        const reply = await get('/api/log?after=0');
        return reply.entries.length >= 4 && reply;
    });
    assert.deepEqual(new Set(log.entries.map(e => e.kind)), new Set(['connected', 'subscribed', 'client_event', 'api_event']));
    assert.ok(log.entries.every(e => e.app === 'app-id'));
    assert.deepEqual((await get('/api/apps')).apps, [{ id: 'app-id', connections: 1 }]);
    assert.deepEqual((await get('/api/channels?app=app-id')).channels, [['presence-room', 1]]);
    assert.deepEqual((await get('/api/members?app=app-id&channel=presence-room')).members, [{ id: '7', info: { name: 'Ada' } }]);
    assert.ok(!JSON.stringify(log).includes('app-secret'));

    const send = event => call(server, '/api/events', 'pw', { method: 'POST', body: JSON.stringify({ app: 'app-id', event }) });
    const received = once(channel, 'sent');
    const waiting = get(`/api/log?after=${log.last}`);
    assert.equal((await send({ name: 'sent', channel: 'presence-room', data: '{"n":3}' })).status, 200);
    assert.deepEqual(await received, { n: 3 });
    assert.equal((await waiting).entries[0].event, 'sent');
    assert.equal((await send({ name: 'sent' })).status, 400);
});
