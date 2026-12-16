---
title: "AI assistants (MCP)"
description: "Connect Claude and other MCP clients to your library, on the desktop or self-hosted."
sidebar_position: 4
---

KizunaShelf can act as a [Model Context Protocol](https://modelcontextprotocol.io/) (MCP) server, so an assistant can search your library, answer questions about it, and, if you allow it, make changes. There are two ways to connect:

- [**Desktop app**](#desktop-app): for an assistant on the same computer. There is no token or address to set up.
- [**Self-hosted web server**](#self-hosted-web-server): for an assistant that reaches your library over the network.

The iOS app does not include an MCP server.

Whatever the assistant reads, including your notes and daily-note mentions, is sent to the AI service behind it.

## Desktop app

Open **Settings → Connect an AI assistant** and copy the setup for your client:

- **Claude Code:** run the command in a terminal.
- **Claude Desktop:** go to **Settings → Developer → Edit Config**, paste the configuration into the file, and restart Claude Desktop. If the file already lists other servers, add only the `kizunashelf` entry to its `mcpServers`.
- **Other clients:** use the same program and arguments for a server of type *stdio*.

The assistant can only read unless you select **Allow changes** before copying.

The client starts KizunaShelf in the background with the `mcp` argument. No window opens, and the app itself does not have to be running. These arguments can follow `mcp`:

| Argument | Effect |
| --- | --- |
| `--allow-writes` | Lets the assistant [make changes](#what-it-can-change). |
| `--vault <path>` | Uses this vault, given as an absolute path, instead of the one open in the app. |

Without `--vault`, the server uses the vault that was open in the app when the client started it. After switching vaults, restart the client or reconnect the server.

### If it does not connect

- **The app moved.** The setup contains the app's full path, so copy it again after moving the app. An AppImage's file name includes its version, so this also applies after an update unless you give the file a fixed name.
- **macOS:** move KizunaShelf to the Applications folder before copying the setup. macOS may also ask whether the assistant's app can access the folder your vault is in.
- **Nothing is open.** Open a vault in KizunaShelf first, or pass `--vault`.

## Self-hosted web server

### Turn it on

Generate a token:

```bash
openssl rand -hex 32
```

Start the server with it:

```bash
docker run -p 127.0.0.1:8787:8787 \
  -v /path/to/vault:/vault \
  -e KIZUNASHELF_MCP_TOKEN=your-token \
  ghcr.io/mudkipme/kizunashelf:latest
```

The endpoint is `/mcp` on the same address as the app. Anyone with the token can read the whole library, so treat it like a password. To revoke it, change the value and restart.

### Use HTTPS

KizunaShelf does not handle HTTPS itself. Put it behind the same [reverse proxy](../reference/web-server.md#deployment-boundary) as the web app, and the endpoint becomes `https://your-host/mcp`. Plain HTTP is only suitable for `localhost`.

The endpoint does not use the web app's password login. If your proxy adds its own login page, exclude `/mcp` from it.

### Connect a client

For Claude Code:

```bash
claude mcp add --transport http kizunashelf https://your-host/mcp \
  --header "Authorization: Bearer your-token"
```

Other clients need the Streamable HTTP transport and a way to send that `Authorization` header. Clients that only support signing in with OAuth cannot connect.

### Allow changes

The assistant can only read by default. To let it make changes, enable both settings:

```bash
-e KIZUNASHELF_CONTENT_WRITABLE=true \
-e KIZUNASHELF_MCP_WRITABLE=true
```

## What it can change

When changes are allowed, the assistant can create, edit, rate, log, and delete entities, mark episodes, add items found on metadata providers, and edit hand-made lists. Deleted entities move to the vault's `.trash` folder. Edits overwrite the file, so keep [backups or version history](./syncing.md#versioning).

It cannot change the schema, import a library, or edit smart lists.

## Dates

A self-hosted server may run in a different time zone from yours; the Docker image uses UTC. The assistant supplies the date for anything it logs, so mention the day if it matters.
