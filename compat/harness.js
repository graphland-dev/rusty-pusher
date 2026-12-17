// Starts servers and clients for the tests. TARGET selects what is tested: `rust` (the default) runs
// the local binary, `soketi` the original's Docker image.
import { spawn, execFileSync } from 'node:child_process';
import http from 'node:http';
import { createHmac } from 'node:crypto';
import Pusher from 'pusher';
import PusherJS from 'pusher-js';
import WebSocket from 'ws';

export const TARGET = process.env.TARGET || 'rust';
const BINARY = process.env.BINARY || new URL('../target/debug/rustypusher', import.meta.url).pathname;
const IMAGE = 'quay.io/soketi/soketi:1.6-16-alpine';

let nextPort = 21000 + Math.floor(Math.random() * 2000) * 4;
const cleanups = [];
export const defer = fn => cleanups.push(fn);
export async function cleanup() {
    while (cleanups.length) await cleanups.pop()();
}

export const sleep = ms => new Promise(r => setTimeout(r, ms));
export async function until(check, what = 'condition', ms = 8000) {
    const end = Date.now() + ms;
    let last;
    while (Date.now() < end) {
        try { if (last = await check()) return last; } catch (e) { last = e; }
        await sleep(20);
    }
    throw new Error(`timed out waiting for ${what}: ${last}`);
}

/** Addresses of the services, as seen by a server running as `target`. */
export function services(target) {
    const docker = target === 'soketi';
    const at = (host, port, published) => docker ? [host, port] : ['127.0.0.1', published];
    const [redis, redisPort] = at('redis', 6379, 16379);
    const [mysql, mysqlPort] = at('mysql', 3306, 13306);
    const [postgres, postgresPort] = at('postgres', 5432, 15432);
    return {
        host: docker ? 'host.docker.internal' : '127.0.0.1',
        env: {
            DB_REDIS_HOST: redis, DB_REDIS_PORT: redisPort,
            DB_MYSQL_HOST: mysql, DB_MYSQL_PORT: mysqlPort, DB_MYSQL_USERNAME: 'testing', DB_MYSQL_PASSWORD: 'testing', DB_MYSQL_DATABASE: 'testing',
            DB_POSTGRES_HOST: postgres, DB_POSTGRES_PORT: postgresPort, DB_POSTGRES_USERNAME: 'testing', DB_POSTGRES_PASSWORD: 'testing', DB_POSTGRES_DATABASE: 'testing',
            ADAPTER_NATS_SERVERS: JSON.stringify([at('nats', 4222, 14222).join(':')]),
        },
    };
}

/** `env` uses the variable names without their prefix. */
export async function startServer(env = {}, target = TARGET) {
    const port = nextPort++;
    const metricsPort = nextPort++;
    env = {
        PORT: port, METRICS_SERVER_PORT: metricsPort, METRICS_ENABLED: true, SHUTDOWN_GRACE_PERIOD: 300,
        DEFAULT_APP_ENABLE_CLIENT_MESSAGES: true,
        ...services(target).env,
        ...env,
    };
    const vars = Object.entries(env).map(([k, v]) => [k.startsWith('AWS_') ? k : `${target === 'soketi' ? 'SOKETI' : 'RUSTYPUSHER'}_${k}`, typeof v === 'string' ? v : JSON.stringify(v)]);
    let log = '';
    let child;
    const name = `rustypusher-compat-${port}`;
    if (target === 'soketi') {
        child = spawn('docker', ['run', '--rm', '--init', '--name', name, '--network', 'rustypusher-compat_default',
            '-p', `127.0.0.1:${port}:${port}`, '-p', `127.0.0.1:${metricsPort}:${metricsPort}`,
            ...vars.flatMap(([k, v]) => ['-e', `${k}=${v}`]), IMAGE]);
    } else {
        child = spawn(BINARY, ['start'], { env: { PATH: process.env.PATH, ...Object.fromEntries(vars) } });
    }
    child.stdout.on('data', d => log += d);
    child.stderr.on('data', d => log += d);
    const exited = new Promise(resolve => child.on('exit', code => resolve(code)));
    let code;
    exited.then(c => code = c);

    const server = {
        target, port, metricsPort, exited, log: () => log,
        stop: async (signal = 'SIGTERM') => {
            if (code !== undefined) return code;
            if (target === 'soketi') execFileSync('docker', ['kill', '-s', signal, name], { stdio: 'ignore' });
            else child.kill(signal);
            return exited;
        },
        metrics: async () => {
            const text = await (await fetch(`http://127.0.0.1:${metricsPort}/metrics`)).text();
            return Object.fromEntries(text.split('\n').filter(l => l && !l.startsWith('#') && l.includes('app_id="app-id"'))
                .map(l => [l.split('{')[0].replace(/^(soketi|rustypusher)_/, ''), Number(l.split(' ').pop())]));
        },
    };
    defer(() => server.stop('SIGKILL'));
    await until(async () => {
        if (code !== undefined) throw new Error(`server exited with ${code}`);
        return (await fetch(`http://127.0.0.1:${port}/ready`)).ok;
    }, 'server to start', 20000).catch(e => { throw new Error(`${e.message}\n${log}`); });
    return server;
}

export const sign = (data, secret = 'app-secret') => createHmac('sha256', secret).update(data).digest('hex');

/** The real browser client. `user` is used for presence channels and user authentication. */
export function newClient(server, { user, key = 'app-key', options = {} } = {}) {
    const client = new PusherJS(key, {
        cluster: 'x', wsHost: '127.0.0.1', wsPort: server.port, forceTLS: false, disableStats: true, enabledTransports: ['ws'],
        channelAuthorization: {
            customHandler: ({ socketId, channelName }, callback) => {
                callback(null, backend(server).authorizeChannel(socketId, channelName, channelName.startsWith('presence-') ? user : undefined));
            },
        },
        userAuthentication: {
            customHandler: ({ socketId }, callback) => callback(null, backend(server).authenticateUser(socketId, user)),
        },
        ...options,
    });
    defer(() => client.disconnect());
    return client;
}

export const connected = client => once(client.connection, 'connected');

export function once(emitter, event, ms = 8000) {
    return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`no ${event} event`)), ms);
        emitter.bind(event, data => { clearTimeout(timer); resolve(data); });
    });
}

export async function subscribe(client, name) {
    const channel = client.subscribe(name);
    const done = once(channel, 'pusher:subscription_succeeded');
    const failed = new Promise((_, reject) => channel.bind('pusher:subscription_error', e => reject(Object.assign(new Error(JSON.stringify(e)), e))));
    channel.info = await Promise.race([done, failed]);
    return channel;
}

/** Collect every payload of an event. */
export function collect(emitter, event) {
    const items = [];
    emitter.bind(event, data => items.push(data));
    return items;
}

/** The real server-side library. */
export function backend(server, options = {}) {
    return new Pusher({
        appId: 'app-id', key: 'app-key', secret: 'app-secret', host: '127.0.0.1', port: server.port, useTLS: false,
        encryptionMasterKeyBase64: 'nxzvbGF+f8FGhk/jOaZvgMle1tqxzF/VfUZLBLhhaH0=', ...options,
    });
}

/** A bare WebSocket that records each message, for checking exact bytes. */
export async function rawClient(server, key = 'app-key') {
    const ws = new WebSocket(`ws://127.0.0.1:${server.port}/app/${key}?protocol=7`);
    const messages = [];
    ws.on('message', m => messages.push(m.toString()));
    const closed = new Promise(resolve => ws.on('close', code => resolve(code)));
    ws.on('error', () => {});
    defer(() => ws.terminate());
    const client = {
        ws, messages, closed,
        send: m => ws.send(typeof m === 'string' ? m : JSON.stringify(m)),
        next: async () => JSON.parse(await until(() => messages.shift(), 'a message')),
        subscribe: (channel, data = {}) => client.send({ event: 'pusher:subscribe', data: { channel, ...data } }),
    };
    client.open = async () => {
        client.id = JSON.parse((await client.next()).data).socket_id;
        return client;
    };
    return client;
}

/** Receives webhooks and checks their signatures. */
export async function webhookReceiver(server = { target: TARGET }) {
    const requests = [];
    const listener = http.createServer((req, res) => {
        let body = '';
        req.on('data', d => body += d);
        req.on('end', () => {
            requests.push({
                path: req.url, headers: req.headers, body: JSON.parse(body),
                valid: req.headers['x-pusher-signature'] === sign(body) && req.headers['x-pusher-key'] === 'app-key',
            });
            res.end('{}');
        });
    });
    await new Promise(resolve => listener.listen(0, '0.0.0.0', resolve));
    defer(() => new Promise(resolve => { listener.close(resolve); listener.closeAllConnections(); }));
    return {
        requests,
        url: `http://${services(server.target).host}:${listener.address().port}`,
        events: () => requests.flatMap(r => r.body.events),
    };
}
