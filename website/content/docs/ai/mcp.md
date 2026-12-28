---
title: MCP servers
description: Give your chats tools, from servers on the web or on your PC.
---

[Model Context Protocol](https://modelcontextprotocol.io) servers offer tools a model can call, such as reading a folder or
searching an issue tracker. Turn them on under **Settings → AI → MCP Servers**.

## Add one

| Field | What goes in |
| --- | --- |
| Name | Also its handle: `GitHub` becomes `@github` |
| Connection | **HTTP** for one on the web, **Command** for one on this PC |
| URL | `https://…`; plain `http` only for `localhost` |
| Authentication | A header, or **OAuth** to sign in in your browser |
| Command, Arguments | For example `npx` and `-y @modelcontextprotocol/server-filesystem C:\Work` |
| Environment | `NAME=value`, one per line |
| Trust | Ask Each Chat, Always Allow or Never Allow |

**Test Connection** counts its tools. Credentials are kept in the Windows Credential Manager. A server on your PC runs as
you: **add only commands you trust**.

For OAuth, leave the client fields empty if the provider allows it. If it wants your own client, register
`http://127.0.0.1:4962/callback` there.

## In a chat

Ajar asks before the first tool call of each chat. **Always Allow** remembers it for the server, **Allow This Chat** for this
one, **Don't Allow** refuses that single call. Every call stands in the reply.

Begin a message with a handle, `@github …`, to offer only that server's tools. In the chat window, **+ → Tools** chooses
servers for one chat.

Tools work with API connections, Codex and Claude. The local model, Grok, OpenCode and Cursor get none.

Servers stop after ten minutes without use. **Tool call rounds** limits how often a reply may call them, 25 times at first.
