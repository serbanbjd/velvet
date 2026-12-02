# WebSocket requests

A WebSocket request opens a connection and keeps it open: you send messages and see every
message the server sends back, as they arrive.

## Making one

- Press the plug button next to **New Request** in the sidebar, or
- pick **WS** in the method menu of any request.

Enter the URL (`ws://` or `wss://`; `http://` and `https://` work too) and press **Connect**
(or Enter in the URL bar). Press **Disconnect** to close the connection normally (code 1000).
Closing the tab, or opening another workspace, closes it too.

## The opening handshake

The connection starts as an ordinary HTTP `GET`, so everything that applies to an HTTP
request applies to it:

- `{{variables}}` from the active environment, the collection and its folders, and globals,
- **Params**, **Path** parameters and **Headers** (and the headers its folders add), for
  example a `Sec-WebSocket-Protocol` header to ask for a subprotocol,
- **Auth**, inherited from the collection or folder or set on the request (bearer token,
  basic, API key, OAuth 2),
- the network settings: proxy, extra certificate authorities, client certificates, and the
  workspace's cookies,
- the request's **Settings**: Verify TLS, Follow redirects and the timeout for connecting.

If the server doesn't switch to WebSocket, the response pane shows its status and body (a
`401`'s message, a `404` page), so you can see why.

## Sending messages

The **Message** tab holds the message to send. JSON is colored and can be beautified;
`{{variables}}` in it are filled in when it is sent. Press **Send** (or Ctrl/Cmd+Enter).

**Save message** keeps the message with the request under a name. Saved messages are listed
under the composer: **Load** puts one in the composer, **Send** sends it as it is.

The composer's message and the saved messages are saved with the request, and in its
`<request>.yaml` for a collection kept as a folder:

```yaml
name: Live prices
kind: websocket
method: GET
url: wss://{{host}}/prices
websocket:
  message: '{"type": "subscribe", "symbol": "VLVT"}'
  saved:
  - name: Unsubscribe
    text: '{"type": "unsubscribe", "symbol": "VLVT"}'
```

## The message log

The response pane lists what happened on the connection, newest first: messages sent
(an arrow in the accent color) and received (a green arrow), with their size and time, and when it connected
and disconnected (with the close code and reason). Click a message to see all of it,
pretty-printed if it is JSON. Filter the list by text, or show only sent or received
messages. **Clear** empties it. Binary messages are shown as hex.

The log is kept while Velvet runs, up to the latest 1,000 entries. Each connection is also
added to the history, with the server's answer to the handshake.

## Not supported yet

- Scripts and captures don't run for WebSocket requests. The collection runner (in the
  app and in velvet-cli) skips them, and sending one with velvet-cli says to open it in
  Velvet instead.
- Messages are sent as text; there is no way to send a binary message.
- Postman and Insomnia WebSocket requests aren't imported yet.
