import { afterEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import http from 'node:http';
import https from 'node:https';
import { DynamoDBClient, CreateTableCommand, PutItemCommand } from '@aws-sdk/client-dynamodb';
import { SQSClient, CreateQueueCommand } from '@aws-sdk/client-sqs';
import WebSocket from 'ws';
import {
    TARGET, backend, cleanup, collect, connected, newClient, once, rawClient, sign, sleep, startServer, subscribe, until, webhookReceiver,
} from './harness.js';

afterEach(cleanup);
const original = TARGET === 'soketi';
const john = { user_id: 1, user_info: { name: 'John' } };
const alice = { user_id: 'alice', user_info: { name: 'Alice' } };
const unique = () => `t${Date.now()}${Math.floor(Math.random() * 1e6)}`;
const local = port => original ? `http://${{ 18000: 'dynamodb:8000', 19324: 'sqs:9324' }[port]}` : `http://127.0.0.1:${port}`;
const aws = { AWS_ACCESS_KEY_ID: 'x', AWS_SECRET_ACCESS_KEY: 'x', AWS_REGION: 'us-east-1' };
const credentials = { accessKeyId: 'x', secretAccessKey: 'x' };

const round = async server => {
    const client = newClient(server, { user: john });
    await connected(client);
    const got = once(await subscribe(client, 'private-x'), 'e');
    await backend(server).trigger('private-x', 'e', 'hello');
    assert.equal(await got, 'hello');
    const bad = await rawClient(server, 'missing');
    assert.equal((await bad.next()).data.code, 4001);
};

for (const cached of [false, true]) {
    for (const driver of ['mysql', 'postgres', 'dynamodb']) {
        test(`apps from ${driver}${cached ? ', cached' : ''}`, async () => {
            if (driver === 'dynamodb') await seedDynamo();
            await round(await startServer({
                // The static app has another secret, so that the app must come from the database.
                DEFAULT_APP_SECRET: 'wrong', APP_MANAGER_DRIVER: driver, APP_MANAGER_CACHE_ENABLED: cached, APP_MANAGER_CACHE_TTL: 10,
                APP_MANAGER_DYNAMODB_ENDPOINT: local(18000), APP_MANAGER_DYNAMODB_REGION: 'us-east-1', ...aws,
            }));
        });
    }
}

async function seedDynamo() {
    const client = new DynamoDBClient({ endpoint: 'http://127.0.0.1:18000', region: 'us-east-1', credentials });
    const throughput = { ReadCapacityUnits: 100, WriteCapacityUnits: 100 };
    const key = AttributeName => [{ AttributeName, KeyType: 'HASH' }];
    await client.send(new CreateTableCommand({
        TableName: 'apps', KeySchema: key('AppId'), ProvisionedThroughput: throughput,
        AttributeDefinitions: ['AppId', 'AppKey'].map(AttributeName => ({ AttributeName, AttributeType: 'S' })),
        GlobalSecondaryIndexes: [{ IndexName: 'AppKeyIndex', KeySchema: key('AppKey'), Projection: { ProjectionType: 'ALL' }, ProvisionedThroughput: throughput }],
    })).catch(e => { if (e.name !== 'ResourceInUseException') throw e; });
    const flag = v => ({ B: Buffer.from(String(v)) });
    await client.send(new PutItemCommand({ TableName: 'apps', Item: {
        AppId: { S: 'app-id' }, AppKey: { S: 'app-key' }, AppSecret: { S: 'app-secret' }, MaxConnections: { N: '-1' }, EnableClientMessages: flag(false),
        Enabled: flag(true), MaxBackendEventsPerSecond: { N: '-1' }, MaxClientEventsPerSecond: { N: '-1' }, MaxReadRequestsPerSecond: { N: '-1' }, Webhooks: { S: '[]' },
    } }));
}

test('webhooks through a redis queue', async () => {
    await queued({ QUEUE_DRIVER: 'redis', DB_REDIS_KEY_PREFIX: unique() });
});

for (const batch of [false, true]) {
    test(`webhooks through SQS${batch ? ', batched' : ''}`, async () => {
        const client = new SQSClient({ endpoint: 'http://127.0.0.1:19324', region: 'us-east-1', credentials });
        const { QueueUrl } = await client.send(new CreateQueueCommand({ QueueName: `${unique()}.fifo`, Attributes: { FifoQueue: 'true' } }));
        await queued({
            QUEUE_DRIVER: 'sqs', QUEUE_SQS_REGION: 'us-east-1', QUEUE_SQS_ENDPOINT: local(19324), QUEUE_SQS_PROCESS_BATCH: batch,
            QUEUE_SQS_URL: local(19324) + new URL(QueueUrl).pathname, ...aws,
        });
    });
}

async function queued(env) {
    const hook = await webhookReceiver();
    const server = await startServer({ ...env, DEFAULT_APP_WEBHOOKS: [{ url: hook.url, event_types: ['channel_occupied', 'channel_vacated', 'member_added', 'member_removed'] }] });
    const client = newClient(server, { user: john });
    await connected(client);
    await subscribe(client, 'presence-x');
    await until(() => hook.events().length === 2);
    client.unsubscribe('presence-x');
    await until(() => hook.events().length === 4);
    await sleep(300);
    assert.deepEqual(hook.events().map(e => e.name).sort(), ['channel_occupied', 'channel_vacated', 'member_added', 'member_removed']);
    assert.ok(hook.requests.every(r => r.valid));
}

test('redis rate limiter and cache are shared between nodes', async () => {
    const env = { DB_REDIS_KEY_PREFIX: unique(), RATE_LIMITER_DRIVER: 'redis', CACHE_DRIVER: 'redis', ADAPTER_DRIVER: 'redis', ADAPTER_REDIS_PREFIX: unique(), DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC: 3 };
    const [a, b] = await Promise.all([startServer(env), startServer(env)]);
    await backend(a).trigger('cache-x', 'e', 'cached');
    await backend(b).trigger('cache-x', 'e', 'cached');
    const third = await backend(a).trigger('cache-x', 'e', 'cached');
    assert.equal(third.headers.get('x-ratelimit-remaining'), '0');
    const last = await backend(b).trigger('cache-x', 'e', 'no').then(r => r.text(), e => e.body);
    assert.equal(JSON.parse(last).code, 429);
    const client = newClient(b);
    await connected(client);
    assert.equal(await once(client.subscribe('cache-x'), 'e'), 'cached');
});

// Several nodes. The mixed pairs check that a deployment can be migrated one node at a time.
const pairs = original ? [['soketi', 'soketi']] : [['rust', 'rust'], ['rust', 'soketi'], ['soketi', 'rust']];
for (const driver of ['redis', 'nats']) {
    for (const pair of pairs) {
        test(`two nodes over ${driver}: ${pair.join(' and ')}`, async () => {
            const env = {
                ADAPTER_DRIVER: driver, ADAPTER_REDIS_PREFIX: unique(), ADAPTER_NATS_PREFIX: unique(), DEFAULT_APP_USER_AUTHENTICATION: true, USER_AUTHENTICATION_TIMEOUT: 60000,
                ...(pair.includes('soketi') ? { ADAPTER_NATS_NODES_NUMBER: 2 } : {}),
            };
            const [one, two] = await Promise.all(pair.map(target => startServer(env, target)));
            await sleep(500);
            const get = async (server, path, params) => (await backend(server).get({ path, params })).json();

            const a = newClient(one, { user: { ...john, id: 'user-1' } });
            const b = newClient(two, { user: { ...alice, id: 'user-1' } });
            await Promise.all([connected(a), connected(b)]);

            // Broadcasts and client events.
            const channels = [await subscribe(a, 'private-c'), await subscribe(b, 'private-c')];
            const inboxes = channels.map(c => collect(c, 'e'));
            for (const server of [one, two]) await backend(server).trigger('private-c', 'e', { text: 'é😀' });
            await until(() => inboxes.every(i => i.length === 2));
            await backend(two).trigger('private-c', 'e', 'not for a', { socket_id: a.connection.socket_id });
            await until(() => inboxes[1].length === 3);
            const typed = channels.map(c => collect(c, 'client-typing'));
            channels[0].trigger('client-typing', { n: 1 });
            await until(() => typed[1].length === 1);
            await sleep(150);
            assert.equal(inboxes[0].length, 2);
            assert.deepEqual(typed, [[], [{ n: 1 }]]);

            // Presence.
            const pa = await subscribe(a, 'presence-p');
            const [added, removed] = [collect(pa, 'pusher:member_added'), collect(pa, 'pusher:member_removed')];
            const pb = await subscribe(b, 'presence-p');
            assert.deepEqual(pb.info.members, { 1: { name: 'John' }, alice: { name: 'Alice' } });
            await until(() => added.length === 1);
            const again = newClient(one, { user: alice });
            await connected(again);
            assert.equal((await subscribe(again, 'presence-p')).info.count, 2);
            for (const server of [one, two]) {
                // The original counts a user once per node.
                const user_count = server.target === 'soketi' ? 3 : 2;
                assert.deepEqual(await get(server, '/channels/presence-p'), { subscription_count: 3, occupied: true, user_count });
                assert.deepEqual((await get(server, '/channels/presence-p/users')).users.map(u => u.id).sort(), [1, 'alice']);
                assert.deepEqual((await get(server, '/channels')).channels, {
                    'private-c': { subscription_count: 2, occupied: true }, 'presence-p': { subscription_count: 3, occupied: true },
                });
            }
            b.unsubscribe('presence-p');
            await sleep(300);
            assert.deepEqual([added.length, removed.length], [1, 0]);
            again.disconnect();
            await until(() => removed.length === 1);

            // Users.
            const mail = [a, b].map(c => collect(c.user, 'mail'));
            for (const c of [a, b]) { c.signin(); await once(c, 'pusher:signin_success'); }
            await backend(one).sendToUser('user-1', 'mail', 'hi');
            await until(() => mail.every(m => m.length === 1));
            const errors = [a, b].map(c => collect(c.connection, 'error'));
            await backend(two).terminateUserConnections('user-1');
            await until(() => errors.every(e => e[0]?.data.code === 4009));
        });
    }
}

test('connection limit across nodes', async () => {
    const env = { ADAPTER_DRIVER: 'redis', ADAPTER_REDIS_PREFIX: unique(), DEFAULT_APP_MAX_CONNS: 2 };
    const [one, two] = await Promise.all([startServer(env), startServer(env)]);
    await (await rawClient(one)).open();
    await (await rawClient(two)).open();
    for (const server of [one, two]) assert.equal((await (await rawClient(server)).next()).data.code, 4100);
});

test('a node that dies does not block the others', async () => {
    const env = { ADAPTER_DRIVER: 'redis', ADAPTER_REDIS_PREFIX: unique(), ADAPTER_REDIS_REQUESTS_TIMEOUT: 1000 };
    const [one, two] = await Promise.all([startServer(env), startServer(env)]);
    await (await rawClient(two)).open();
    await two.stop('SIGKILL');
    await sleep(200);
    const client = newClient(one, { user: john });
    await connected(client);
    assert.equal((await subscribe(client, 'presence-p')).info.count, 1);
});

test('recovers when redis restarts its connections', async () => {
    const env = { ADAPTER_DRIVER: 'redis', ADAPTER_REDIS_PREFIX: unique(), ADAPTER_REDIS_REQUESTS_TIMEOUT: 1000 };
    const [one, two] = await Promise.all([startServer(env), startServer(env)]);
    const client = newClient(two);
    await connected(client);
    const inbox = collect(await subscribe(client, 'c'), 'e');
    const redis = (...args) => execFileSync('docker', ['exec', 'rustypusher-compat-redis-1', 'redis-cli', ...args]).toString();
    redis('client', 'kill', 'type', 'pubsub');
    redis('client', 'kill', 'type', 'normal');
    await until(async () => {
        await backend(one).trigger('c', 'e', 'x');
        await sleep(200);
        return inbox.length;
    }, 'messages after reconnecting', 15000);
});

test('TLS', { skip: original }, async () => {
    const dir = mkdtempSync(`${tmpdir()}/rustypusher-`);
    execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1', '-subj', '/CN=localhost', '-addext', 'subjectAltName=DNS:localhost', '-keyout', `${dir}/key.pem`, '-out', `${dir}/cert.pem`], { stdio: 'ignore' });
    const env = { SSL_CERT: `${dir}/cert.pem`, SSL_KEY: `${dir}/key.pem` };
    // The harness waits over plain HTTP, so start the server by hand.
    const { spawn } = await import('node:child_process');
    const port = 23999;
    const child = spawn(process.env.BINARY || new URL('../target/debug/rustypusher', import.meta.url).pathname, ['start'], {
        env: { RUSTYPUSHER_PORT: String(port), RUSTYPUSHER_METRICS_SERVER_PORT: '23998', RUSTYPUSHER_SSL_CERT: env.SSL_CERT, RUSTYPUSHER_SSL_KEY: env.SSL_KEY },
    });
    try {
        const ca = readFileSync(env.SSL_CERT);
        const body = await until(() => new Promise((resolve, reject) => https.get(`https://localhost:${port}/ready`, { ca }, r => { r.on('data', d => resolve(String(d))); }).on('error', reject)), 'TLS');
        assert.equal(body, 'OK');
        const ws = new WebSocket(`wss://localhost:${port}/app/app-key`, { ca });
        const message = await new Promise((resolve, reject) => { ws.on('message', m => resolve(String(m))); ws.on('error', reject); });
        assert.match(message, /connection_established/);
        ws.close();
    } finally { child.kill('SIGKILL'); }
});

// Each Redis feature (pub/sub, scripts, streams, cache) on the other kinds of deployment.
for (const [name, redis] of Object.entries({
    cluster: {
        DB_REDIS_CLUSTER_NODES: [17000, 17001, 17002].map(port => ({ host: '127.0.0.1', port })),
        ADAPTER_REDIS_CLUSTER_MODE: true, CACHE_REDIS_CLUSTER_MODE: true, QUEUE_REDIS_CLUSTER_MODE: true, RATE_LIMITER_REDIS_CLUSTER_MODE: true,
    },
    sentinel: { DB_REDIS_SENTINELS: [{ host: '127.0.0.1', port: 17020 }], DB_REDIS_INSTANCE_NAME: 'main', DB_REDIS_PASSWORD: 'secret', DB_REDIS_DB: 2 },
})) {
    test(`redis ${name}`, { skip: original }, async () => {
        const hook = await webhookReceiver();
        const env = {
            ...redis, DB_REDIS_KEY_PREFIX: unique(), ADAPTER_REDIS_PREFIX: unique(), DEFAULT_APP_MAX_BACKEND_EVENTS_PER_SEC: 2,
            ADAPTER_DRIVER: 'redis', CACHE_DRIVER: 'redis', QUEUE_DRIVER: 'redis', RATE_LIMITER_DRIVER: 'redis',
            DEFAULT_APP_WEBHOOKS: [{ url: hook.url, event_types: ['channel_occupied'] }],
        };
        const [one, two] = await Promise.all([startServer(env), startServer(env)]);
        const client = newClient(two);
        await connected(client);
        const channel = client.subscribe('cache-x');
        await once(channel, 'pusher:cache_miss');
        const got = once(channel, 'e');
        await backend(one).trigger('cache-x', 'e', 'hi');
        assert.equal(await got, 'hi');
        await backend(two).trigger('cache-x', 'e', 'hi');
        await assert.rejects(backend(one).trigger('cache-x', 'e', 'hi'), { status: 429 });
        const late = newClient(one);
        await connected(late);
        assert.equal(await once(late.subscribe('cache-x'), 'e'), 'hi');
        await until(() => hook.events().length === 1);
    });
}

test('lambda webhooks', { skip: original }, async () => {
    const calls = [];
    const lambda = http.createServer((req, res) => {
        let body = '';
        req.on('data', d => body += d).on('end', () => { calls.push([req.url, req.headers['x-amz-invocation-type'], JSON.parse(body)]); res.end('{}'); });
    });
    await new Promise(resolve => lambda.listen(0, '127.0.0.1', resolve));
    try {
        const server = await startServer({ ...aws, DEFAULT_APP_WEBHOOKS: [{
            lambda_function: 'hook', event_types: ['channel_occupied'],
            lambda: { async: true, region: 'us-east-1', client_options: { endpoint: `http://127.0.0.1:${lambda.address().port}` } },
        }] });
        await (await (await rawClient(server)).open()).subscribe('c');
        await until(() => calls.length);
        const [url, type, { payload, headers }] = calls[0];
        assert.deepEqual([url, type, payload.events], ['/2015-03-31/functions/hook/invocations', 'Event', [{ name: 'channel_occupied', channel: 'c' }]]);
        assert.equal(headers['X-Pusher-Signature'], sign(JSON.stringify(payload)));
    } finally { lambda.closeAllConnections(); lambda.close(); }
});
