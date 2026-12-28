---
title: AI Chat
description: Ask in the palette or in a window, with a model on your PC, a tool you already use or your own API key.
---

Turn it on under **Settings → AI**. While it is off there are no AI commands and nothing is sent.

- **Quick AI** is a screen of the palette. [[Tab]] in the launcher sends what you typed as a question.
- **AI Chat** is a window with your chats on the left. [[Ctrl J]] moves a Quick AI chat there.

Both share one history.

![The AI Chat window with code, a table and formulas](/shots/chat-light.webp)

| Key | Does |
| --- | --- |
| [[Enter]] | Send; [[Shift Enter]] for a new line in the window |
| [[Ctrl .]] | Stop the reply |
| [[Ctrl N]] | A new chat |
| [[Ctrl R]] | Ask again |
| [[Ctrl Shift C]] | Copy the last reply |
| [[Ctrl P]] | Choose the model, in Quick AI |
| [[Ctrl Y]] | Chat history, in Quick AI |
| [[Ctrl B]] | Show or hide the sidebar, in the window |
| [[Ctrl F]] | Find in the chat, in the window |

Replies are formatted, with code, formulas and numbered sources. A reply goes on while the palette is closed.

## Models

**Settings → AI → Providers → Manage…** lists them. Each has a switch and a list of models to show.

### On your PC

**Local Model** talks to [Ollama](https://ollama.com) or any server with an OpenAI-compatible address on this PC, at
`localhost:11434` unless you change it. Nothing leaves the PC. If the server doesn't answer, Ajar says so; it never switches
to a paid service by itself.

### Tools you already use

**Codex, Claude, Grok, OpenCode and Cursor** work through their own command-line programs, with the sign-in you have there.
Ajar neither asks for nor keeps their keys, and uses them for chat only: their file and shell tools are off. Cursor is the
exception, as its program can read, but not change, its own empty workspace.

### Your own key

OpenAI, Anthropic, Google Gemini, OpenRouter, or any OpenAI-compatible address. Keys are kept in the Windows Credential
Manager, never in settings, logs or backups. A key belongs to the address you saved it for and is never sent to another.

## Attachments

Paste or drop pictures, PDFs and text files. What a model can't read is refused at once, with the reason.

## Web search

Off at first. It works with Codex and OpenRouter, and shows what was searched for.

## Settings worth knowing

- **Opens to** and **Start a new conversation after** decide whether you come back to the last chat.
- **System prompt** adds your own instructions to every chat, except with the model on your PC. A chat preset's
  instructions take their place.
- Chats are kept until you delete them, unless **Keep conversations** says 7 days, 30 days or 3 months. Pinned ones stay.

[MCP servers](/docs/ai/mcp) give a model tools. No AI setting is part of a [backup](/docs/reference/backup).
