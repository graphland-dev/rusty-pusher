import { afterEach, test } from 'node:test';
import assert from 'node:assert/strict';
import {
    TARGET, backend, cleanup, collect, connected, newClient, once, rawClient, sign, sleep, startServer, subscribe, until, webhookReceiver,
} from './harness.js';

afterEach(cleanup);
const original = TARGET === 'soketi';

/**
 * The body of a failed API call. The original means to send the code as the HTTP status too, but
 * always sends 200, because it writes the CORS headers first. rustypusher sends the real status.
 */
async function failure(call) {
    const [status, text] = await call.then(async r => [r.status, await r.text()], e => [e.status, e.body]);
    const body = JSON.parse(text);
    assert.equal(status, original ? 200 : body.code);
    return body;
}
const john = { user_id: 1, user_info: { name: 'John' } };
const alice = { user_id: 'alice', user_info: { name: 'Alice' } };

test('exact messages of the protocol', async () => {
    const server = await startServer();
    const a = await rawClient(server);
    const hello = await a.next();
    assert.equal(hello.event, 'pusher:connection_established');
    const { socket_id, activity_timeout } = JSON.parse(hello.data);
    assert.match(socket_id, /^\d+\.\d+$/);
    assert.equal(activity_timeout, 30);

    a.send({ event: 'pusher:ping', data: {} });
    assert.equal(await until(() => a.messages.shift()), '{"event":"pusher:pong","data":{}}');

    a.subscribe('public');
    assert.equal(await until(() => a.messages.shift()), '{"event":"pusher_internal:subscription_succeeded","channel":"public"}');

    await backend(server).trigger('public', 'e', { a: 1, text: 'é "q" 😀' });
    assert.equal(await until(() => a.messages.shift()), JSON.stringify({ event: 'e', channel: 'public', data: JSON.stringify({ a: 1, text: 'é "q" 😀' }) }));

    const data = JSON.stringify(john);
    a.subscribe('presence-x', { channel_data: data, auth: 'app-key:' + sign(`${socket_id}:presence-x:${data}`) });
    assert.equal(await until(() => a.messages.shift()), JSON.stringify({
        event: 'pusher_internal:subscription_succeeded', channel: 'presence-x',
        data: '{"presence":{"ids":[1],"hash":{"1":{"name":"John"}},"count":1}}',
    }));

    const b = await (await rawClient(server)).open();
    const aliceData = JSON.stringify(alice);
    b.subscribe('presence-x', { channel_data: aliceData, auth: 'app-key:' + sign(`${b.id}:presence-x:${aliceData}`) });
    assert.equal(await until(() => a.messages.shift()), JSON.stringify({
        event: 'pusher_internal:member_added', channel: 'presence-x', data: '{"user_id":"alice","user_info":{"name":"Alice"}}',
    }));
    b.send({ event: 'client-hi', channel: 'presence-x', data: { x: [1, null] } });
    assert.equal(await until(() => a.messages.shift()), '{"event":"client-hi","channel":"presence-x","data":{"x":[1,null]},"user_id":"alice"}');
    b.ws.close();
    assert.equal(await until(() => a.messages.shift()), JSON.stringify({
        event: 'pusher_internal:member_removed', channel: 'presence-x', data: '{"user_id":"alice"}',
    }));
});

test('malformed input is ignored and the connection survives', async () => {
    const server = await startServer();
    const a = await (await rawClient(server)).open();
    for (const junk of ['', '{', 'null', '5', '"x"', '[]', '{}', '{"event":5}', '{"event":"nope"}', '{"event":"client-x","data":1}']) a.send(junk);
    a.ws.send(Buffer.from([0xff, 0xfe]));
    a.send({ event: 'pusher:ping', data: {} });
    assert.equal((await a.next()).event, 'pusher:pong');
    // Binary frames with valid JSON are accepted.
    a.ws.send(Buffer.from('{"event":"pusher:ping"}'));
    assert.equal((await a.next()).event, 'pusher:pong');
});

test('connection errors', async () => {
    const server = await startServer({ DEFAULT_APP_MAX_CONNS: 1 });
    const bad = await rawClient(server, 'nope');
    assert.deepEqual(await bad.next(), { event: 'pusher:error', data: { code: 4001, message: 'App key nope does not exist.' } });
    assert.equal(await bad.closed, 4001);

    const first = await (await rawClient(server)).open();
    const second = await rawClient(server);
    assert.equal((await second.next()).data.code, 4100);
    assert.equal(await second.closed, 4100);
    first.ws.close();
    await first.closed;
    await sleep(200);
    await (await rawClient(server)).open();
});

test('disabled app', async () => {
    const server = await startServer({ DEFAULT_APP_ENABLED: false });
    const ws = await rawClient(server);
    assert.deepEqual(await ws.next(), { event: 'pusher:error', data: { code: 4003, message: 'The app is not enabled.' } });
    assert.equal(await ws.closed, 4003);
});

test('public, private and encrypted channels with the official clients', async () => {
    const server = await startServer();
    const client = newClient(server, { user: john });
    await connected(client);
    for (const name of ['room', 'private-room', 'private-encrypted-room']) {
        const channel = await subscribe(client, name);
        const got = once(channel, 'greeting');
        await backend(server).trigger(name, 'greeting', { message: 'hello' });
        assert.deepEqual(await got, { message: 'hello' }, name);
        client.unsubscribe(name);
        await sleep(100);
        const missed = collect(channel, 'greeting');
        await backend(server).trigger(name, 'greeting', { message: 'bye' });
        await sleep(150);
        assert.deepEqual(missed, []);
    }
});

test('wrong signatures are refused', async () => {
    const server = await startServer();
    const a = await (await rawClient(server)).open();
    const refused = channel => ({
        event: 'pusher:subscription_error', channel, data: { type: 'AuthError', error: 'The connection is unauthorized.', status: 401 },
    });
    const data = JSON.stringify(john);
    const good = sign(`${a.id}:private-a`);
    for (const [channel, extra] of [
        ['private-a', {}], ['private-a', { auth: '' }], ['private-a', { auth: 'app-key:' }], ['private-a', { auth: `other:${good}` }],
        ['private-encrypted-a', { auth: `app-key:${good}` }], ['presence-a', { channel_data: data, auth: 'app-key:' + sign(`${a.id}:presence-a`) }],
    ]) {
        a.subscribe(channel, extra);
        assert.deepEqual(await a.next(), refused(channel));
    }
    a.subscribe('private-a', { auth: `app-key:${good}` });
    assert.equal((await a.next()).event, 'pusher_internal:subscription_succeeded');
    a.subscribe('presence-a', { auth: 'x' });
    assert.deepEqual((await a.next()).data, { type: 'ServerError', error: 'A server error has occured.', status: 4302 });
});

test('limits', async () => {
    const server = await startServer({
        CHANNEL_LIMITS_MAX_NAME_LENGTH: 25, PRESENCE_MAX_MEMBER_SIZE: 1, PRESENCE_MAX_MEMBERS: 1, EVENT_MAX_NAME_LENGTH: 20,
        EVENT_MAX_SIZE_IN_KB: 1, EVENT_MAX_CHANNELS_AT_ONCE: 2, EVENT_MAX_BATCH_SIZE: 2,
    });
    const a = await (await rawClient(server)).open();
    const error = async () => (await a.next()).data;
    a.subscribe('x'.repeat(26));
    assert.deepEqual(await error(), { type: 'LimitReached', error: 'The channel name is longer than the allowed 25 characters.', status: 4009 });
    a.subscribe('not allowed');
    assert.deepEqual((await error()).status, 4009);

    const join = (c, channel, member) => {
        const data = JSON.stringify(member);
        c.subscribe(channel, { channel_data: data, auth: 'app-key:' + sign(`${c.id}:${channel}:${data}`) });
    };
    join(a, 'presence-a', { user_id: 1, user_info: { x: 'x'.repeat(1024) } });
    assert.deepEqual(await error(), { type: 'LimitReached', error: 'The maximum size for a channel member is 1 KB.', status: 4301 });
    join(a, 'presence-a', john);
    assert.equal((await a.next()).event, 'pusher_internal:subscription_succeeded');
    const b = await (await rawClient(server)).open();
    join(b, 'presence-a', alice);
    assert.deepEqual((await b.next()).data, { type: 'LimitReached', error: 'The maximum members per presence channel limit was reached', status: 4100 });

    a.send({ event: 'client-' + 'x'.repeat(20), channel: 'presence-a', data: {} });
    assert.deepEqual(await a.next(), { event: 'pusher:error', channel: 'presence-a', data: { code: 4301, message: 'Event name is too long. Maximum allowed size is 20.' } });
    a.send({ event: 'client-a', channel: 'presence-a', data: 'x'.repeat(1025) });
    assert.deepEqual(await error(), { code: 4301, message: 'The event data should be less than 1 KB.' });

    const api = backend(server);
    assert.deepEqual(await failure(api.trigger(['a', 'b', 'c'], 'e', 'x')), { error: 'Cannot broadcast to more than 2 channels at once', code: 400 });
    assert.deepEqual(await failure(api.trigger('a', 'x'.repeat(21), 'x')), { error: 'Event name is too long. Maximum allowed size is 20.', code: 400 });
    assert.deepEqual(await failure(api.trigger('a', 'e', 'x'.repeat(1025))), { error: 'The event data should be less than 1 KB.', code: 413 });
    assert.equal((await api.trigger('a', 'e', 'x'.repeat(1024))).status, 200);
    assert.deepEqual(await failure(api.triggerBatch(Array(3).fill({ channel: 'a', name: 'e', data: 'x' }))), { error: 'Cannot batch-send more than 2 messages at once', code: 400 });
});

test('client events', async () => {
    const server = await startServer({ DEFAULT_APP_MAX_CLIENT_EVENTS_PER_SEC: 3 });
    const [a, b] = [newClient(server, { user: john }), newClient(server, { user: alice })];
    await Promise.all([connected(a), connected(b)]);
    const channel = await subscribe(a, 'private-chat');
    const received = collect(await subscribe(b, 'private-chat'), 'client-typing');
    const echoed = collect(channel, 'client-typing');
    const errors = collect(a.connection, 'error');
    for (let i = 0; i < 4; i++) channel.trigger('client-typing', { i });
    await until(() => received.length === 3 && errors.length === 1);
    assert.deepEqual(received, [{ i: 0 }, { i: 1 }, { i: 2 }]);
    assert.deepEqual(echoed, []);
    assert.equal(errors[0].data.message, 'The rate limit for sending client events exceeded the quota.');
    await sleep(1000);
    channel.trigger('client-typing', { i: 9 });
    await until(() => received.length === 4);

    // Not subscribed: silently ignored.
    const raw = await (await rawClient(server)).open();
    raw.send({ event: 'client-typing', channel: 'private-chat', data: {} });
    await sleep(150);
    assert.equal(received.length, 4);
});

test('client events can be disabled', async () => {
    const server = await startServer({ DEFAULT_APP_ENABLE_CLIENT_MESSAGES: false });
    const a = await (await rawClient(server)).open();
    a.send({ event: 'client-x', channel: 'c', data: {} });
    assert.deepEqual(await a.next(), { event: 'pusher:error', channel: 'c', data: { code: 4301, message: 'The app does not have client messaging enabled.' } });
});

test('presence channels', async () => {
    const server = await startServer();
    const a = newClient(server, { user: john });
    await connected(a);
    const channel = await subscribe(a, 'presence-room');
    assert.equal(channel.info.count, 1);
    assert.deepEqual(channel.info.me, { id: 1, info: { name: 'John' } });
    const [added, removed] = [collect(channel, 'pusher:member_added'), collect(channel, 'pusher:member_removed')];

    // The same user on two connections joins once and leaves once.
    const [b, c] = [newClient(server, { user: alice }), newClient(server, { user: alice })];
    await Promise.all([connected(b), connected(c)]);
    assert.equal((await subscribe(b, 'presence-room')).info.count, 2);
    assert.equal((await subscribe(c, 'presence-room')).info.count, 2);
    await sleep(100);
    assert.deepEqual(added, [{ id: 'alice', info: { name: 'Alice' } }]);

    const api = backend(server);
    const get = async path => (await api.get({ path })).json();
    assert.deepEqual(await get('/channels/presence-room'), { subscription_count: 3, occupied: true, user_count: 2 });
    assert.deepEqual((await get('/channels/presence-room/users')).users, [{ id: 1 }, { id: 'alice' }]);

    b.disconnect();
    await sleep(150);
    assert.deepEqual(removed, []);
    c.unsubscribe('presence-room');
    await until(() => removed.length === 1);
    assert.equal(channel.members.count, 1);
});

test('cache channels', async () => {
    const server = await startServer({ CHANNEL_CACHE_TTL: 2 });
    const api = backend(server);
    for (const name of ['cache-a', 'private-cache-a', 'private-encrypted-cache-a', 'presence-cache-a']) {
        const a = newClient(server, { user: john });
        await connected(a);
        const channel = a.subscribe(name);
        await once(channel, 'pusher:cache_miss');
        await api.trigger(name, 'update', { v: 1 });
        await api.trigger(name, 'update', { v: 2 });
        const late = newClient(server, { user: alice });
        await connected(late);
        assert.deepEqual(await once(late.subscribe(name), 'update'), { v: 2 }, name);
    }
    await sleep(3500);
    const a = newClient(server);
    await connected(a);
    await once(a.subscribe('cache-a'), 'pusher:cache_miss');
});

test('user authentication', async () => {
    const server = await startServer({ DEFAULT_APP_USER_AUTHENTICATION: true, USER_AUTHENTICATION_TIMEOUT: 700 });
    const user = { id: '7', name: 'X' };
    const [a, b, other] = [newClient(server, { user }), newClient(server, { user }), newClient(server, { user: { id: 'other' } })];
    const inboxes = [a, b, other].map(c => collect(c.user, 'mail'));
    const terminated = [a, other].map(c => collect(c.connection, 'error'));
    for (const c of [a, b, other]) { c.signin(); await once(c, 'pusher:signin_success'); }

    await backend(server).sendToUser('7', 'mail', { n: 1 });
    await until(() => inboxes[0].length && inboxes[1].length);
    b.disconnect();
    await sleep(900);
    assert.deepEqual(inboxes, [[{ n: 1 }], [{ n: 1 }], []]);
    assert.equal(a.connection.state, 'connected');

    await backend(server).terminateUserConnections('7');
    await until(() => terminated[0].length);
    assert.deepEqual(terminated[0][0].data, { code: 4009, message: 'You got disconnected by the app.' });
    await sleep(100);
    assert.deepEqual(terminated[1], []);

    const silent = await (await rawClient(server)).open();
    assert.deepEqual(await silent.next(), { event: 'pusher:error', data: { code: 4009, message: 'Connection not authorized within timeout.' } });
    assert.equal(await silent.closed, 4009);

    const forged = await (await rawClient(server)).open();
    forged.send({ event: 'pusher:signin', data: { auth: 'app-key:x', user_data: '{"id":"7"}' } });
    assert.deepEqual((await forged.next()).data, { code: 4009, message: 'Connection not authorized.' });
    assert.equal(await forged.closed, 4009);

    const nobody = await (await rawClient(server)).open();
    nobody.send({ event: 'pusher:signin', data: { auth: 'app-key:' + sign(`${nobody.id}::user::{}`), user_data: '{}' } });
    assert.deepEqual((await nobody.next()).data, { code: 4009, message: 'The returned user data must contain the "id" field.' });

    // Joining a private channel also counts as being authenticated.
    const joined = await (await rawClient(server)).open();
    joined.subscribe('private-a', { auth: 'app-key:' + sign(`${joined.id}:private-a`) });
    await joined.next();
    await sleep(900);
    assert.equal(joined.ws.readyState, 1);
});

test('REST API', async () => {
    const server = await startServer();
    const api = backend(server);
    const get = async (path, params) => (await api.get({ path, params })).json();
    const a = newClient(server);
    await connected(a);
    const one = await subscribe(a, 'one');
    await subscribe(a, 'two');

    assert.deepEqual(await get('/channels'), { channels: { one: { subscription_count: 1, occupied: true }, two: { subscription_count: 1, occupied: true } } });
    assert.deepEqual(Object.keys((await get('/channels', { filter_by_prefix: 'tw' })).channels), ['two']);
    assert.deepEqual(await get('/channels/one'), { subscription_count: 1, occupied: true });
    assert.deepEqual(await get('/channels/none'), { subscription_count: 0, occupied: false });

    const events = collect(one, 'e');
    await api.triggerBatch([{ channel: 'one', name: 'e', data: { n: 1 } }, { channel: 'one', name: 'e', data: { n: 2 } }]);
    await api.trigger(['one', 'two'], 'e', { n: 3 });
    await api.trigger('one', 'e', { n: 4 }, { socket_id: a.connection.socket_id });
    await api.trigger('one', 'e', { n: 5 });
    await until(() => events.length === 4);
    assert.deepEqual(events.map(e => e.n), [1, 2, 3, 5]);

    assert.deepEqual(await failure(api.get({ path: '/channels/one/users' })), { error: 'The channel must be a presence channel.', code: 400 });
    assert.deepEqual(await failure(backend(server, { secret: 'bad' }).trigger('one', 'e', 'x')), { error: 'The secret authentication failed', code: 401 });
    assert.deepEqual(await failure(backend(server, { appId: 'bad' }).trigger('one', 'e', 'x')), { error: 'The app bad could not be found.', code: 404 });
    const post = body => api.post({ path: '/events', body });
    for (const body of [{}, { name: 'e', data: 'x' }, { channel: 'c', data: 'x' }, { name: 'e', channel: 'c' }, { name: 'e', channel: 'c', data: '' }]) {
        assert.deepEqual(await failure(post(body)), { error: 'The received data is incorrect', code: 400 });
    }
    // Structured data is delivered as is.
    const structured = once(one, 'obj');
    await post({ name: 'obj', channel: 'one', data: { deep: [1] } });
    assert.deepEqual(await structured, { deep: [1] });
});

test('REST rate limits', async () => {
    const server = await startServer({ DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC: 3, DEFAULT_APP_MAX_READ_REQ_PER_SEC: 1 });
    const api = backend(server);
    const ok = await api.trigger(['a', 'b'], 'e', 'x');
    assert.equal(ok.headers.get('x-ratelimit-limit'), '3');
    assert.equal(ok.headers.get('x-ratelimit-remaining'), '1');
    assert.ok(Number(ok.headers.get('retry-after')) <= 1);
    assert.deepEqual(await failure(api.trigger(['a', 'b'], 'e', 'x')), { error: 'Too many requests.', code: 429 });
    await api.get({ path: '/channels' });
    assert.equal((await failure(api.get({ path: '/channels' }))).code, 429);
    await sleep(1050);
    await api.trigger('a', 'e', 'x');
});

test('health, usage and unknown routes', async () => {
    const server = await startServer();
    const get = (path, port = server.port) => fetch(`http://127.0.0.1:${port}${path}`);
    for (const port of [server.port, server.metricsPort]) {
        for (const path of ['/', '/ready']) {
            const res = await get(path, port);
            assert.deepEqual([res.status, await res.text()], [200, 'OK']);
            assert.equal(res.headers.get('access-control-allow-origin'), '*');
        }
        // The original's metrics server drops the connection instead.
        if (!original || port === server.port) assert.equal((await get('/nope', port)).status, 404);
    }
    assert.deepEqual(Object.keys((await (await get('/usage', server.metricsPort)).json()).memory), ['free', 'used', 'total', 'percent']);
    assert.equal((await get('/app/app-key')).status, 404);
});

test('path prefix and numeric-looking credentials', async () => {
    const server = await startServer({ DEFAULT_APP_ID: '12345', DEFAULT_APP_KEY: 'k1', DEFAULT_APP_SECRET: 's1' });
    const a = newClient(server, { key: 'k1' });
    await connected(a);
    const channel = await subscribe(a, 'c');
    const got = once(channel, 'e');
    await backend(server, { appId: '12345', key: 'k1', secret: 's1' }).trigger('c', 'e', 'x');
    assert.equal(await got, 'x');
});

test('metrics', async () => {
    const server = await startServer();
    const a = newClient(server);
    await connected(a);
    await subscribe(a, 'c');
    const gone = newClient(server);
    await connected(gone);
    gone.disconnect();
    await backend(server).trigger('c', 'e', 'x');
    await sleep(200);
    const m = await server.metrics();
    assert.equal(m.connected, 1);
    assert.equal(m.new_connections_total, 2);
    assert.equal(m.new_disconnections_total, 1);
    assert.equal(m.http_calls_received_total, 1);
    assert.equal(m.ws_messages_received_total, 1);
    assert.equal(m.ws_messages_sent_total, 4); // Two greetings, a confirmation and an event.
    assert.ok(m.socket_received_bytes > 0 && m.socket_transmitted_bytes > 0 && m.http_received_bytes > 0 && m.http_transmitted_bytes > 0);
    const json = await (await fetch(`http://127.0.0.1:${server.metricsPort}/metrics?json=1`)).json();
    const connectedMetric = json.find(x => /^(soketi|rustypusher)_connected$/.test(x.name));
    assert.deepEqual([connectedMetric.type, connectedMetric.values[0].value], ['gauge', 1]);
});

test('webhooks', async () => {
    const hook = await webhookReceiver();
    const server = await startServer({
        DEFAULT_APP_WEBHOOKS: [
            { url: `${hook.url}/all`, event_types: ['client_event', 'channel_occupied', 'channel_vacated', 'member_added', 'member_removed', 'cache_miss'], headers: { 'X-Custom': 'yes', 'X-Pusher-Key': 'forged' } },
            { url: `${hook.url}/filtered`, event_types: ['channel_occupied'], filter: { channel_name_starts_with: 'presence-', channel_name_ends_with: '-a' } },
        ],
    });
    const a = newClient(server, { user: john });
    await connected(a);
    const id = a.connection.socket_id;
    const channel = await subscribe(a, 'presence-cache-a');
    await until(() => hook.events().length >= 4);
    channel.trigger('client-hi', { x: 1 });
    await until(() => hook.events().length >= 5);
    a.unsubscribe('presence-cache-a');
    await until(() => hook.events().length >= 7);
    await subscribe(a, 'b');
    await until(() => hook.events().length >= 8);
    await sleep(200);

    assert.ok(hook.requests.every(r => r.valid), 'signatures');
    const all = hook.requests.filter(r => r.path === '/all');
    assert.ok(all.every(r => r.headers['x-custom'] === 'yes' && r.headers['content-type'] === 'application/json' && Math.abs(r.body.time_ms - Date.now()) < 10000));
    const events = all.flatMap(r => r.body.events);
    const name = 'presence-cache-a';
    assert.deepEqual(new Set(events.map(e => JSON.stringify(e))), new Set([
        { name: 'channel_occupied', channel: name }, { name: 'member_added', channel: name, user_id: 1 }, { name: 'cache_miss', channel: name },
        { name: 'client_event', channel: name, event: 'client-hi', data: { x: 1 }, socket_id: id, user_id: 1 },
        { name: 'member_removed', channel: name, user_id: 1 }, { name: 'channel_vacated', channel: name }, { name: 'channel_occupied', channel: 'b' },
    ].map(e => JSON.stringify(e))));
    assert.deepEqual(hook.requests.filter(r => r.path === '/filtered').flatMap(r => r.body.events), [{ name: 'channel_occupied', channel: name }]);
});

// The original sends unfiltered batches to every webhook.
test('batched webhooks', { skip: original }, async () => {
    const hook = await webhookReceiver();
    const server = await startServer({
        WEBHOOKS_BATCHING: true, WEBHOOKS_BATCHING_DURATION: 300,
        DEFAULT_APP_WEBHOOKS: [{ url: `${hook.url}/all`, event_types: ['channel_occupied', 'member_added'] }, { url: `${hook.url}/one`, event_types: ['member_added'] }],
    });
    const a = newClient(server, { user: john });
    await connected(a);
    await Promise.all(['presence-1', 'presence-2', 'x'].map(c => subscribe(a, c)));
    await until(() => hook.requests.length === 2);
    await sleep(400);
    assert.equal(hook.requests.length, 2);
    assert.ok(hook.requests.every(r => r.valid));
    const count = path => hook.requests.find(r => r.path === path).body.events.length;
    assert.deepEqual([count('/all'), count('/one')], [5, 2]);
});

test('shutdown asks clients to reconnect', async () => {
    const hook = await webhookReceiver();
    const server = await startServer({ SHUTDOWN_GRACE_PERIOD: 1000, DEFAULT_APP_WEBHOOKS: [{ url: hook.url, event_types: ['channel_vacated'] }] });
    const a = await (await rawClient(server)).open();
    a.subscribe('c');
    await a.next();
    const exit = server.stop('SIGTERM');
    assert.deepEqual(await a.next(), { event: 'pusher:error', data: { code: 4200, message: 'Server closed. Please reconnect shortly.' } });
    assert.equal(await a.closed, 4200);
    assert.equal((await failure(fetch(`http://127.0.0.1:${server.port}/ready`))).code, 500);
    const late = await rawClient(server);
    assert.equal((await late.next()).data.code, 4200);
    assert.equal(await exit, 0);
    assert.equal(hook.events().length, 1);
});

test('nothing is left behind after clients vanish', async () => {
    const server = await startServer();
    const clients = await Promise.all(Array.from({ length: 50 }, async (_, i) => {
        const c = await (await rawClient(server)).open();
        const data = JSON.stringify({ user_id: i % 10 });
        c.subscribe('presence-x', { channel_data: data, auth: 'app-key:' + sign(`${c.id}:presence-x:${data}`) });
        c.subscribe(`room-${i}`);
        return c;
    }));
    const get = async path => (await backend(server).get({ path })).json();
    await until(async () => Object.keys((await get('/channels')).channels).length === 51);
    assert.deepEqual(await get('/channels/presence-x'), { subscription_count: 50, occupied: true, user_count: 10 });
    clients.forEach((c, i) => i % 2 ? c.ws.terminate() : c.ws.close());
    await until(async () => Object.keys((await get('/channels')).channels).length === 0);
    assert.equal((await server.metrics()).connected, 0);
});
