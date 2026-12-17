# Backend configuration

Your backend sends events through the REST API. Any Pusher server library can do that once it knows
the address of your server. The credentials have to match those of [your app](../app-management/introduction.md).

## Laravel

Set the broadcasting connection and the address of the server in `.env`:

```dotenv
BROADCAST_CONNECTION=pusher

PUSHER_APP_ID=app-id
PUSHER_APP_KEY=app-key
PUSHER_APP_SECRET=app-secret
PUSHER_HOST=127.0.0.1
PUSHER_PORT=6001
PUSHER_SCHEME=http
PUSHER_APP_CLUSTER=mt1
```

Before Laravel 11 the first variable is called `BROADCAST_DRIVER`.

Recent versions of Laravel read all of these already. In an older application, check that
`config/broadcasting.php` passes them on:

```php
'pusher' => [
    'driver' => 'pusher',
    'key' => env('PUSHER_APP_KEY'),
    'secret' => env('PUSHER_APP_SECRET'),
    'app_id' => env('PUSHER_APP_ID'),
    'options' => [
        'host' => env('PUSHER_HOST', '127.0.0.1'),
        'port' => env('PUSHER_PORT', 6001),
        'scheme' => env('PUSHER_SCHEME', 'http'),
        'encrypted' => true,
        'useTLS' => env('PUSHER_SCHEME') === 'https',
    ],
],
```

You also need the Pusher library, with `composer require pusher/pusher-php-server`.

Broadcast events are queued by default, so nothing is sent unless `php artisan queue:work` is running.

## PHP

```php
$pusher = new Pusher\Pusher('app-key', 'app-secret', 'app-id', [
    'host' => '127.0.0.1',
    'port' => 6001,
    'scheme' => 'http',
    'useTLS' => false,
]);

$pusher->trigger('chat-room', 'message', ['text' => 'Hello!']);
```

## Node.js

```js
import Pusher from 'pusher';

const pusher = new Pusher({
    appId: 'app-id',
    key: 'app-key',
    secret: 'app-secret',
    host: '127.0.0.1',
    port: 6001,
    useTLS: false,
});

await pusher.trigger('chat-room', 'message', { text: 'Hello!' });
```

To authorize users for private and presence channels:

```js
app.post('/broadcasting/auth', (req, res) => {
    const { socket_id, channel_name } = req.body;
    // First make sure that this user may join the channel.
    const member = { user_id: req.user.id, user_info: { name: req.user.name } };
    res.send(pusher.authorizeChannel(socket_id, channel_name, member));
});
```

Pass the member only for presence channels.

## Other languages

Look for the options `host`, `port`, and `scheme` or `useTLS` in your library. Without one, see the
[HTTP API](../http-api.md).

## Troubleshooting

The [debugger](../advanced-usage/debugger.md) shows the requests of your backend and why they failed:

| Status | Meaning |
| --- | --- |
| `401` | The secret is wrong, or a proxy changed the path or query of the request |
| `404` | There is no app with this id |
| `413` | The event is [too large](../rate-limiting-and-limits/events-and-channels-limits.md) |
| `429` | The app has used up its [rate limit](../rate-limiting-and-limits/rate-limiting.md) |
