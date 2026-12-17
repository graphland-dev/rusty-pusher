# Client configuration

Any client for the Pusher protocol works. They have to be told to connect to your server instead of
Pusher's.

## pusher-js

```js
import Pusher from 'pusher-js';

const pusher = new Pusher('app-key', {
    cluster: 'mt1',
    wsHost: '127.0.0.1',
    wsPort: 6001,
    forceTLS: false,
    disableStats: true,
    enabledTransports: ['ws', 'wss'],
});

pusher.subscribe('chat-room').bind('message', data => console.log(data));
```

- `cluster` is required by the library, but has no effect when `wsHost` is set.
- `enabledTransports` has to be set to `['ws', 'wss']`. Otherwise the client tries transports that
  rustypusher does not have whenever a connection fails.

### With TLS

```js
const pusher = new Pusher('app-key', {
    cluster: 'mt1',
    wsHost: 'ws.example.com',
    wssPort: 443,
    forceTLS: true,
    disableStats: true,
    enabledTransports: ['ws', 'wss'],
});
```

### Private and presence channels

Your backend decides who may join these, and signs its answer with the app's secret. Tell the client
where to ask:

```js
const pusher = new Pusher('app-key', {
    // ...
    channelAuthorization: { endpoint: '/broadcasting/auth' },
});

const channel = pusher.subscribe('presence-chat');
channel.bind('pusher:subscription_succeeded', members => console.log(members.count));
channel.bind('pusher:member_added', member => console.log(member.id, member.info));
```

### Client events

Clients can send events to each other without your backend. Their name has to contain `client-`:

```js
channel.trigger('client-typing', { name: 'John' });
```

This is off by default. Turn it on for [the app](../app-management/array-driver.md), for instance with
`RUSTYPUSHER_DEFAULT_APP_ENABLE_CLIENT_MESSAGES=true`. The server passes such events on without looking at
their contents, so do not trust them more than any other user input.

## Laravel Echo

```js
import Echo from 'laravel-echo';
import Pusher from 'pusher-js';

window.Pusher = Pusher;

window.Echo = new Echo({
    broadcaster: 'pusher',
    key: import.meta.env.VITE_PUSHER_APP_KEY,
    cluster: import.meta.env.VITE_PUSHER_APP_CLUSTER,
    wsHost: import.meta.env.VITE_PUSHER_HOST,
    wsPort: import.meta.env.VITE_PUSHER_PORT,
    wssPort: import.meta.env.VITE_PUSHER_PORT,
    forceTLS: import.meta.env.VITE_PUSHER_SCHEME === 'https',
    disableStats: true,
    enabledTransports: ['ws', 'wss'],
});

Echo.private(`orders.${orderId}`).listen('OrderShipped', e => console.log(e.order));
```

With these in the `.env` file of your application:

```dotenv
VITE_PUSHER_APP_KEY="${PUSHER_APP_KEY}"
VITE_PUSHER_HOST="${PUSHER_HOST}"
VITE_PUSHER_PORT="${PUSHER_PORT}"
VITE_PUSHER_SCHEME="${PUSHER_SCHEME}"
VITE_PUSHER_APP_CLUSTER="${PUSHER_APP_CLUSTER}"
```

Vite puts these values into your JavaScript, so build it again after changing them. If browsers reach
the server at a different address than your backend does, as is common with Docker, give
`VITE_PUSHER_HOST` and the others values of their own.

Next, [configure Laravel itself](backend-configuration.md#laravel).
