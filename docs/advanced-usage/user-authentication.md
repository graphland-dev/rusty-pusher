# User authentication

A client can sign in as a user. Your backend can then send events to that user, or disconnect them,
without knowing which connections they have.

Turn it on with `enableUserAuthentication` for an [app](../app-management/introduction.md), or
`RUSTYPUSHER_DEFAULT_APP_USER_AUTHENTICATION=true` for the default one.

> [!WARNING]
> Once it is on, every client has to sign in or subscribe to a private or presence channel soon after
> connecting. Clients that only use public channels are disconnected.

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_USER_AUTHENTICATION_TIMEOUT` | `30000` | Milliseconds that a client has for this |

## Signing in

In the client, with the `userAuthentication` endpoint of your backend:

```js
const pusher = new Pusher('app-key', {
    // ...
    userAuthentication: { endpoint: '/pusher/user-auth' },
});

pusher.signin();
```

In the backend, for the user that is logged in:

```js
app.post('/pusher/user-auth', (req, res) => {
    res.send(pusher.authenticateUser(req.body.socket_id, { id: String(req.user.id) }));
});
```

The `id` is required. You can add `user_info` and other data.

## Sending events to a user

```js
await pusher.sendToUser('42', 'notification', { text: 'Your order has shipped' });
```

```js
pusher.user.bind('notification', data => console.log(data.text));
```

All connections of the user receive it.

## Disconnecting a user

```js
await pusher.terminateUserConnections('42');
```

This closes all connections of the user, also those to [other servers](horizontal-scaling.md), with code
`4009`. Clients do not reconnect by themselves after that. Revoke the user's access in your backend
first, or they can sign in again after loading the page.
