# Debugger

The debugger is a web page that shows what happens on your server while it happens: who connects, which
channels they join, the events that are sent, webhooks, and everything that is refused and why.

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_DEBUGGER_ENABLED` | `false` | Turn the debugger on |
| `RUSTYPUSHER_DEBUGGER_PASSWORD` | | Its password. Without one, the server makes one up each time it starts. |

```bash
RUSTYPUSHER_DEBUGGER_ENABLED=true rustypusher start
```

Open `http://localhost:6001/debugger` and sign in with the password that the server printed:

```text
INFO the password for the debugger is 5f0c1d…
INFO debugger on http://localhost:6001/debugger
```

With a [path prefix](../getting-started/configuration.md#general-settings), the page is below it too, such
as `/ws/debugger`.

## What you can do

- Follow the activity of all apps or a single one, by type or by searching. Click **+** for all details.
- See which channels exist, how many subscribers they have, and who is in a presence channel.
- Send an event to any channel, to test your clients without your backend. Text that is not JSON is sent
  as it is. These events have the same size limits as others, but no rate limit.

## Finding a problem

| You see | Likely cause |
| --- | --- |
| Nothing at all | The client connects to another host or port, or a proxy does not pass on WebSockets |
| **Refused** | The app key is wrong, the app is disabled, or it has too many connections |
| **Not allowed** | Your backend signed the subscription with the wrong secret, or a limit was reached |
| **API error** with `401` | The backend uses the wrong secret |
| **API error** with `404` | The backend uses the wrong app id |
| An **Event**, but the client does nothing | The client is subscribed to another channel, or listens for another event name. Laravel Echo puts `App\Events\` before names that do not start with a dot. |
| No **Event** | The backend did not send it. In Laravel, check that a queue worker is running. |

## On a production server

> [!WARNING]
> Whoever has the password can read all messages, including those of private channels, and send events as
> any of your apps. Use a long one, and only open the page over HTTPS.

Turn the debugger off when you do not need it. It costs nothing then. While it is on, the last 1,000
entries are kept in memory, with up to 10 KB of data each, whether the page is open or not.

With [several servers](horizontal-scaling.md), the activity is that of the server that answers the page,
while the numbers of connections and channels are those of all together. Behind a load balancer, open the
page on one server directly.

The end-to-end encrypted contents of `private-encrypted-` channels cannot be read here either. A server in
[`worker` mode](queues.md#running-modes) has no debugger.
