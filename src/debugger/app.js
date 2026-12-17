'use strict';

// Everything shown here comes from clients. Only ever insert it as text, never as HTML.

const ROWS = 1000;
const KINDS = {
    connected: ['Connected', 'connection'],
    disconnected: ['Disconnected', 'connection'],
    refused: ['Refused', 'connection', true],
    signed_in: ['Signed in', 'connection'],
    subscribed: ['Subscribed', 'subscription'],
    unsubscribed: ['Unsubscribed', 'subscription'],
    subscription_error: ['Not allowed', 'subscription', true],
    api_event: ['Event', 'event'],
    client_event: ['Client event', 'event'],
    client_error: ['Client error', 'event', true],
    api_error: ['API error', 'event', true],
    webhook: ['Webhook', 'webhook'],
    webhook_error: ['Webhook failed', 'webhook', true],
};

const $ = id => document.getElementById(id);
const store = sessionStorage;
let password = store.getItem('password') ?? '';
let session = 0; // Outdated loops notice that this has changed, and stop.
let entries = [];
let run;
let last = 0;
let paused = false;
let opened; // The channel whose members are shown.
let app = ''; // The chosen app, or empty for all.
let kind = '';

function element(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
}

async function api(path, body) {
    const response = await fetch(`debugger/api/${path}`, {
        method: body ? 'POST' : 'GET',
        headers: { 'X-Debugger-Password': encodeURIComponent(password) },
        body: body && JSON.stringify(body),
    });
    const reply = await response.json().catch(() => ({ error: `The server answered with status ${response.status}.` }));
    if (response.ok) return reply;
    throw Object.assign(new Error(reply.error), { status: response.status });
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

// --- Signing in ---

async function start() {
    const current = ++session;
    try {
        showApps((await api('apps')).apps);
    } catch (error) {
        if (current !== session) return;
        if (error.status !== 401) {
            $('sign-in').hidden = false;
            $('sign-in-error').textContent = 'Cannot reach the server. Trying again…';
            await sleep(2000);
            return current === session && start();
        }
        return signOut(password && error.message);
    }
    if (current !== session) return;
    store.setItem('password', password);
    $('sign-in').hidden = true;
    $('main').hidden = $('figures').hidden = $('sign-out').hidden = false;
    follow(current);
    refresh(current);
}

function signOut(error) {
    session++;
    password = '';
    store.removeItem('password');
    entries = [];
    last = 0;
    clearRows();
    $('main').hidden = $('figures').hidden = $('sign-out').hidden = true;
    $('sign-in').hidden = false;
    $('sign-in-error').textContent = error || '';
    $('password').focus();
}

$('sign-in').addEventListener('submit', event => {
    event.preventDefault();
    password = $('password').value;
    $('password').value = '';
    start();
});
$('sign-out').addEventListener('click', () => signOut());

// --- Activity ---

async function follow(current) {
    while (current === session) {
        let reply;
        try {
            reply = await api(`log?after=${last}`);
        } catch (error) {
            if (current !== session) return;
            if (error.status === 401) return signOut(error.message);
            $('status').textContent = 'Disconnected, trying again…';
            $('status').className = 'error';
            await sleep(2000);
            continue;
        }
        if (current !== session) return;
        $('status').textContent = paused ? 'Paused' : 'Live';
        $('status').className = '';
        if (run !== undefined && reply.run !== run) {
            // The server was restarted and counts from the beginning again.
            run = reply.run;
            if (last > 0) {
                last = 0;
                continue;
            }
        }
        run = reply.run;
        last = reply.last;
        entries = entries.concat(reply.entries).slice(-ROWS);
        if (!paused) add(reply.entries);
    }
}

function matches(entry) {
    const [, group, failed] = KINDS[entry.kind] ?? [entry.kind, 'event'];
    const search = $('search').value.trim().toLowerCase();
    return (!app || entry.app === app)
        && (!kind || kind === group || (kind === 'error' && failed))
        && (!search || [entry.channel, entry.event, entry.socket_id, entry.text].some(t => t?.toLowerCase().includes(search)));
}

function pretty(text) {
    try {
        let value = JSON.parse(text);
        // The libraries send JSON as a string.
        if (typeof value === 'string') try { value = JSON.parse(value); } catch {}
        return typeof value === 'string' ? value : JSON.stringify(value, null, 2);
    } catch {
        return text;
    }
}

function summarize(entry, failed) {
    if (entry.kind === 'webhook_error') return entry.text.split('\n')[0];
    if (failed) return entry.text.split('\n').slice(0, 2).join(', ');
    if (entry.kind === 'webhook') try {
        return JSON.parse(entry.text).events.map(e => `${e.name} ${e.channel}`).join(', ');
    } catch {} // Cut off.
    return pretty(entry.text).replace(/\s+/g, ' ');
}

/** A table body of its own for each entry, with room for its details. */
function row(entry) {
    const [title, group, failed] = KINDS[entry.kind] ?? [entry.kind, 'event'];
    const body = element('tbody', `${failed ? 'failed' : group}${entry.id % 2 ? ' odd' : ''}`);
    const toggle = element('button', 'toggle', '+');
    toggle.setAttribute('aria-expanded', 'false');
    toggle.setAttribute('aria-label', 'Details');
    const time = new Date(entry.time);
    const message = element('td', 'message');
    if (entry.event) message.append(element('b', '', entry.event), ' ');
    if (entry.text) {
        const line = summarize(entry, failed);
        message.append(line.length > 160 ? line.slice(0, 160) + '…' : line);
    }
    const cells = element('tr');
    const first = element('td');
    first.append(toggle);
    cells.append(
        first,
        element('td', 'time', time.toLocaleTimeString([], { hour12: false }) + '.' + String(time.getMilliseconds()).padStart(3, '0')),
        element('td', 'kind', title), element('td', 'app', entry.app), element('td', 'name', entry.channel), message,
    );
    body.append(cells);

    // Created when it is opened, as most never are.
    toggle.addEventListener('click', () => {
        const open = toggle.textContent === '+';
        toggle.textContent = open ? '−' : '+';
        toggle.setAttribute('aria-expanded', open);
        if (!open) return body.lastChild.remove();
        const details = element('td');
        details.colSpan = 6;
        const list = element('dl');
        for (const [name, value] of [['App', entry.app], ['Channel', entry.channel], [group === 'webhook' ? 'To' : 'Event', entry.event], ['Socket id', entry.socket_id]]) {
            if (value) list.append(element('dt', '', name), element('dd', '', value));
        }
        details.append(list);
        if (entry.text) details.append(element('pre', '', pretty(entry.text)));
        if (entry.cut) details.append(element('p', '', 'Only the first 10 KB are shown.'));
        const row = element('tr', 'details');
        row.append(details);
        body.append(row);
    });
    return body;
}

/** Newest first. Keeps the position of someone reading further down. */
function add(added) {
    const log = $('log');
    const scroll = $('scroll');
    const before = scroll.scrollHeight;
    const position = scroll.scrollTop;
    log.tHead.after(...added.filter(matches).reverse().map(row));
    if (position > 0) scroll.scrollTop = position + scroll.scrollHeight - before;
    while (log.tBodies.length > ROWS) log.lastElementChild.remove();
    $('empty').hidden = log.tBodies.length > 0;
    $('empty').textContent = entries.length ? 'Nothing matches.' : 'Nothing has happened yet. Connect a client or send an event.';
}

function clearRows() {
    $('log').replaceChildren($('log').tHead);
}

function redraw() {
    clearRows();
    add(entries);
}

$('tabs').addEventListener('click', ({ target }) => {
    if (target.dataset.kind === undefined) return;
    kind = target.dataset.kind;
    for (const tab of $('tabs').children) tab.setAttribute('aria-pressed', tab === target);
    redraw();
});
$('search').addEventListener('input', redraw);
$('pause').addEventListener('click', () => {
    paused = !paused;
    $('pause').setAttribute('aria-pressed', paused);
    $('pause').textContent = paused ? 'Resume' : 'Pause';
    $('status').textContent = paused ? 'Paused' : 'Live';
    if (!paused) redraw();
});
$('clear').addEventListener('click', () => {
    entries = [];
    redraw();
});

// --- Apps and channels ---

function showApps(apps) {
    const ids = apps.map(a => a.id);
    if ([...$('send-app').options].map(o => o.value).join('\n') !== ids.join('\n')) {
        const value = $('send-app').value;
        $('send-app').replaceChildren(...ids.map(id => new Option(id, id)));
        if (ids.includes(value)) $('send-app').value = value;
        $('app').replaceChildren(new Option('All apps', ''), ...ids.map(id => new Option(id, id)));
        $('app').value = app;
    }
    const count = apps.filter(a => !app || a.id === app).reduce((sum, a) => sum + a.connections, 0);
    $('connections').textContent = count.toLocaleString();
}

$('app').addEventListener('change', () => {
    app = $('app').value;
    opened = undefined;
    if (app) $('send-app').value = app;
    redraw();
    update().catch(() => {});
});

async function refresh(current) {
    while (current === session) {
        if (!document.hidden) {
            try {
                await update();
            } catch {} // The activity already reports problems.
        }
        await sleep(3000);
    }
}

async function update() {
    const current = app;
    const { apps } = await api('apps');
    const shown = app ? [app] : apps.map(a => a.id).slice(0, 50);
    const channels = (await Promise.all(shown.map(async id =>
        (await api(`channels?app=${encodeURIComponent(id)}`)).channels.map(([name, count]) => ({ app: id, name, count })),
    ))).flat();
    const members = opened && (await api(`members?app=${encodeURIComponent(opened.app)}&channel=${encodeURIComponent(opened.name)}`)).members;
    if (current !== app) return; // Another app was chosen in the meantime.
    showApps(apps);
    showChannels(channels, members);
}

const isOpen = channel => opened?.name === channel.name && opened.app === channel.app;

function type(name) {
    // Like the server: these may be anywhere in a name.
    const types = name.startsWith('presence-') ? ['presence']
        : name.startsWith('private-encrypted-') ? ['encrypted']
        : name.includes('private-') || name.includes('presence-') ? ['private'] : ['public'];
    if (name.includes('cache-')) types.push('cache');
    return types.join(', ');
}

function showChannels(channels, members) {
    $('channel-count').textContent = channels.length.toLocaleString();
    $('channels').hidden = !channels.length;
    $('channels-hint').textContent = !channels.length ? 'Nobody is subscribed to a channel.'
        : channels.length > 200 ? `The first 200 of ${channels.length.toLocaleString()} channels.` : '';
    const focused = document.activeElement?.closest('#channels button')?.dataset.id;

    const action = (text, channel, run) => {
        const button = element('button', 'link', text);
        button.dataset.id = `${text} ${channel.app} ${channel.name}`;
        button.addEventListener('click', run);
        return button;
    };
    $('channels').tBodies[0].replaceChildren(...channels.slice(0, 200).flatMap(channel => {
        const row = element('tr');
        const name = element('td', 'name', channel.name);
        if (!app) name.append(element('small', '', ` ${channel.app}`));
        const actions = element('td');
        actions.append(action('send', channel, () => {
            $('send-app').value = channel.app;
            $('channel').value = channel.name;
            $('event').focus();
        }));
        if (channel.name.startsWith('presence-')) {
            actions.append(' | ', action('members', channel, () => {
                opened = isOpen(channel) ? undefined : channel;
                update().catch(() => {});
            }));
        }
        row.append(name, element('td', '', type(channel.name)), element('td', 'number', channel.count.toLocaleString()), actions);
        if (!isOpen(channel) || !members) return [row];

        const list = element('ol');
        for (const { id, info } of members) {
            const item = element('li', '', String(id));
            if (info !== null) item.append(' ', element('i', '', `(${JSON.stringify(info)})`));
            list.append(item);
        }
        const cell = element('td');
        cell.colSpan = 4;
        cell.append(list);
        const below = element('tr');
        below.append(cell);
        return [row, below];
    }));
    if (focused) [...$('channels').querySelectorAll('button')].find(b => b.dataset.id === focused)?.focus();
}

$('send').addEventListener('submit', async event => {
    event.preventDefault();
    const result = $('send-result');
    const button = $('send').querySelector('button');
    let data = $('data').value;
    // Clients expect a string. Plain text becomes a JSON string, as the server libraries do.
    try { JSON.parse(data); } catch { data = JSON.stringify(data); }
    button.disabled = true;
    result.className = '';
    try {
        await api('events', { app: $('send-app').value, event: { name: $('event').value, channel: $('channel').value, data } });
        result.textContent = 'Sent.';
    } catch (error) {
        result.className = 'error';
        result.textContent = error.message;
    }
    button.disabled = false;
});

if (password) start(); else signOut();
