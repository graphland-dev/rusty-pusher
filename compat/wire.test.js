// Bytes on the wire: framing, hostile input and concurrency.
import { afterEach, test } from 'node:test';
import assert from 'node:assert/strict';
import net from 'node:net';
import { randomBytes } from 'node:crypto';
import { TARGET, backend, cleanup, rawClient, sign, sleep, startServer, until, webhookReceiver } from './harness.js';

afterEach(cleanup);
const original = TARGET === 'soketi';

function frame(opcode, payload = '', { fin = true, masked = true, rsv = 0 } = {}) {
    payload = Buffer.from(payload);
    const size = payload.length < 126 ? [payload.length] : payload.length < 65536 ? [126, payload.length >> 8, payload.length & 255] : null;
    const head = size ? Buffer.from(size) : Buffer.concat([Buffer.from([127]), (b => (b.writeBigUInt64BE(BigInt(payload.length)), b))(Buffer.alloc(8))]);
    if (masked) head[0] |= 0x80;
    const mask = masked ? randomBytes(4) : Buffer.alloc(0);
    return Buffer.concat([Buffer.from([(fin ? 0x80 : 0) | rsv << 4 | opcode]), head, mask, payload.map((b, i) => masked ? b ^ mask[i % 4] : b)]);
}

/** A WebSocket made of a plain socket. */
async function tcp(server, request) {
    const socket = net.connect(server.port, '127.0.0.1');
    let data = Buffer.alloc(0);
    let closed = false;
    socket.on('data', d => data = Buffer.concat([data, d]));
    socket.on('error', () => {});
    socket.on('close', () => closed = true);
    await new Promise(resolve => socket.on('connect', resolve));
    socket.write(request ?? 'GET /app/app-key?protocol=7 HTTP/1.1\r\nHost: x\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n');
    const take = n => until(() => data.length >= n && [data.subarray(0, n), data = data.subarray(n)][0], `${n} bytes`);
    const self = {
        socket, isClosed: () => closed, raw: () => data,
        next: async () => {
            const [a, b] = await take(2);
            assert.equal(b & 0x80, 0, 'server frames are not masked');
            let n = b & 127;
            if (n === 126) n = (await take(2)).readUInt16BE();
            else if (n === 127) n = Number((await take(8)).readBigUInt64BE());
            return [a & 15, n ? await take(n) : Buffer.alloc(0)];
        },
        open: async () => {
            const end = await until(() => data.indexOf('\r\n\r\n') + 1) + 3;
            const head = (await take(end)).toString();
            assert.match(head, /^HTTP\/1\.1 101 /);
            assert.match(head, /sec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK\+xOo=/i);
            await self.next();
            return self;
        },
    };
    return self;
}
const PING = '{"event":"pusher:ping"}';
const isPong = ([op, body]) => { assert.equal(op, 1); assert.equal(JSON.parse(body).event, 'pusher:pong'); };

test('framing', async () => {
    const server = await startServer();
    const ws = await (await tcp(server)).open();
    // One byte at a time.
    for (const byte of frame(1, PING)) { ws.socket.write(Buffer.from([byte])); await sleep(1); }
    isPong(await ws.next());
    // Many messages in one packet.
    ws.socket.write(Buffer.concat(Array(500).fill(frame(1, PING))));
    for (let i = 0; i < 500; i++) isPong(await ws.next());
    // Fragments, with a control frame in between.
    ws.socket.write(Buffer.concat([frame(1, PING.slice(0, 5), { fin: false }), frame(9, 'abc'), frame(0, PING.slice(5, 9), { fin: false }), frame(0, PING.slice(9))]));
    const [op, body] = await ws.next();
    assert.deepEqual([op, body.toString()], [10, 'abc']);
    isPong(await ws.next());
    // Each size of length field.
    for (const size of [125, 126, 65535, 65536, 300000]) {
        ws.socket.write(frame(1, PING + ' '.repeat(size - PING.length)));
        isPong(await ws.next());
    }
    // Closing is answered.
    ws.socket.write(frame(8, Buffer.from([0x03, 0xe8])));
    assert.equal((await ws.next())[0], 8);
    await until(ws.isClosed);
});

test('protocol violations close only that connection', async () => {
    const server = await startServer();
    const good = await (await rawClient(server)).open();
    for (const bytes of [
        frame(1, PING, { rsv: 4 }), frame(3, 'x'), frame(0, 'x'), frame(9, 'x'.repeat(126)), frame(9, 'x', { fin: false }),
        Buffer.concat([frame(1, 'x', { fin: false }), frame(1, 'y')]), frame(1, Buffer.from([0xff])),
        Buffer.from([0x81, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1, 2, 3, 4]),
        ...(original ? [] : [frame(1, PING, { masked: false })]),
    ]) {
        const ws = await (await tcp(server)).open();
        ws.socket.write(bytes);
        await until(ws.isClosed, `closing after ${bytes.subarray(0, 8).toString('hex')}`);
    }
    for (const request of ['GARBAGE\r\n\r\n', '\x16\x03\x01\x02\x00', 'GET / HTTP/1.1\r\n' + 'a: b\r\n'.repeat(20000) + '\r\n', 'POST /apps/app-id/events HTTP/1.1\r\nHost: x\r\nContent-Length: 10\r\n\r\nabc']) {
        const c = await tcp(server, request);
        await sleep(50);
        c.socket.destroy();
    }
    for (let i = 0; i < 200; i++) {
        const ws = await (await tcp(server)).open();
        ws.socket.write(randomBytes(1 + Math.floor(Math.random() * 400)));
        ws.socket.end();
    }
    good.send(PING);
    assert.equal((await good.next()).event, 'pusher:pong');
    await until(async () => (await server.metrics()).connected === 1, 'broken connections to be forgotten');
});

test('a client that does not read cannot hold up the others', async () => {
    const server = await startServer({ EVENT_MAX_SIZE_IN_KB: 1000, HTTP_MAX_REQUEST_SIZE_IN_MB: 10 });
    const stuck = await (await tcp(server)).open();
    stuck.socket.write(frame(1, '{"event":"pusher:subscribe","data":{"channel":"big"}}'));
    await stuck.next();
    stuck.socket.pause();
    const healthy = await (await rawClient(server)).open();
    healthy.subscribe('big');
    await healthy.next();
    const data = 'x'.repeat(200_000);
    for (let i = 0; i < 100; i++) await backend(server).trigger('big', 'e', i + data);
    await until(() => healthy.messages.length === 100);
    healthy.messages.forEach((m, i) => assert.ok(JSON.parse(m).data.startsWith(`${i}x`)));
});

test('order is kept for every subscriber', async () => {
    const server = await startServer();
    const clients = await Promise.all(Array.from({ length: 20 }, async () => (await rawClient(server)).open()));
    for (const c of clients) { c.subscribe('c'); await c.next(); }
    for (let i = 0; i < 300; i++) clients[0].send({ event: 'client-n', channel: 'c', data: { i } });
    await until(() => clients.slice(1).every(c => c.messages.length === 300));
    for (const c of clients.slice(1)) c.messages.forEach((m, i) => assert.equal(JSON.parse(m).data.i, i));
});

// The original sends events for joins and leaves that overlap in an undefined order.
test('members and webhooks stay correct under churn', { skip: original }, async () => {
    const hook = await webhookReceiver();
    const server = await startServer({ DEFAULT_APP_WEBHOOKS: [{ url: hook.url, event_types: ['channel_occupied', 'channel_vacated', 'member_added', 'member_removed'] }] });
    const join = (c, channel, user) => {
        const data = JSON.stringify({ user_id: user });
        c.subscribe(channel, { channel_data: data, auth: 'app-key:' + sign(`${c.id}:${channel}:${data}`) });
    };
    const observer = await (await rawClient(server)).open();
    join(observer, 'presence-x', 'observer');
    const members = new Set(JSON.parse((await observer.next()).data).presence.ids);
    const clients = await Promise.all(Array.from({ length: 40 }, async () => (await rawClient(server)).open()));
    const inside = clients.map(() => false);
    await Promise.all(clients.map(async (c, i) => {
        for (let n = 0; n < 60; n++) {
            if (inside[i] = !inside[i]) { join(c, 'presence-x', `u${i % 10}`); join(c, 'presence-y', `u${i % 10}`); }
            else for (const channel of ['presence-x', 'presence-y']) c.send({ event: 'pusher:unsubscribe', data: { channel } });
            if (Math.random() < 0.3) await sleep(1);
        }
        if (i % 3 === 0) { join(c, 'presence-x', `u${i % 10}`); inside[i] = true; }
    }));
    const expected = new Set(['observer', ...inside.flatMap((x, i) => x ? [`u${i % 10}`] : [])]);
    await sleep(500);
    for (const text of observer.messages) {
        const { event, data } = JSON.parse(text);
        const { user_id } = JSON.parse(data);
        if (event.endsWith('member_added')) { assert.ok(!members.has(user_id), 'added twice'); members.add(user_id); }
        else { assert.ok(members.has(user_id), 'removed twice'); members.delete(user_id); }
    }
    assert.deepEqual(members, expected);
    const { users } = await (await backend(server).get({ path: '/channels/presence-x/users' })).json();
    assert.deepEqual(new Set(users.map(u => u.id)), expected);
    const count = name => hook.events().filter(e => e.channel === 'presence-y' && e.name === name).length;
    await until(() => count('channel_occupied') === count('channel_vacated') && count('member_added') === count('member_removed'));
    assert.ok(count('channel_occupied') > 0);
});
