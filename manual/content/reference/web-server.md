---
title: "Web server"
description: "Environment variables, authentication, logs, and deployment settings."
sidebar_position: 11
---

For the installation walkthrough, see [Self-hosting](../start/self-hosting.md). This reference covers the server; [vault configuration](./config.md) covers the library schema.

## Configuration

The self-hosted web server is configured entirely through environment variables — there is no app config file:

| Variable | Description |
| --- | --- |
| `KIZUNASHELF_VAULT_ROOT` | Absolute path to the single vault this instance serves. Defaults to `/vault` (the conventional Docker mount). |
| `HOST` | Server bind address. The Docker image sets `0.0.0.0` inside the container; publish its port on loopback or a private network. The standalone binary defaults to `127.0.0.1`. |
| `PORT` | Bind port. Defaults to `8787`. |
| `KIZUNASHELF_CONTENT_WRITABLE` | Enables entity create/edit/delete. Defaults to `true` for loopback hosts and `false` otherwise. |
| `KIZUNASHELF_SETTINGS_WRITABLE` | Enables schema (Settings) writes and path suggestions. The Docker image sets `false`; enable it explicitly for setup or schema editing. The standalone binary defaults to `true` for loopback hosts and `false` otherwise. |
| `KIZUNASHELF_CACHE_TTL_MS` | In-memory library cache TTL. Defaults to `10000`. |
| `KIZUNASHELF_INDEX_CACHE_DIR` | Optional host directory for the persistent, disposable library index cache. Keep it outside the vault; unset means the incremental index lives only in memory and is lost on restart. |
| `KIZUNASHELF_TOKEN_CACHE` | Path for the provider OAuth token cache. Defaults to `<tmp>/.kizunashelf.tokens.json` (outside the vault). |
| `RUST_LOG` | Log verbosity. Defaults to `info`. Set `RUST_LOG=kizunashelf=debug` for per-request access logs and cache decisions — see [Logs](#logs). |
| `KIZUNASHELF_WEB_DIST` | Alternate web build path. |
| `KIZUNASHELF_SERVE_WEB` | Set to `false` to serve only the API. |
| `KIZUNASHELF_AUTH_PASSWORD_HASH` | Optional Argon2id password hash. When set, all web UI, API, and asset requests require a login. Unset by default. |
| `KIZUNASHELF_ALLOW_PRIVATE_ASSET_HOSTS` | Set to `true` to let asset downloads reach private/loopback/link-local addresses (e.g. a LAN image host). Off by default; the SSRF guard blocks them (the `198.18.0.0/15` benchmarking range is always allowed). |
| `KIZUNASHELF_TRAKT_CLIENT_ID` | Trakt client id (its `trakt-api-key`) for [importing](./external.md#quick-capture-and-import) a Trakt profile. |
| `KIZUNASHELF_STEAM_API_KEY` | Steam Web API key for importing a Steam library (`GetOwnedGames`). Distinct from the keyless store API the Steam search provider uses. |

**Search-provider credentials** (IGDB, TheTVDB, TMDB, Discogs, MyAnimeList, BGG, Comic Vine, Hardcover, Google Books, …) are also plain environment variables, listed per provider — with each credential's exact env var — on the generated [External providers](./providers.md) page. Each is derived mechanically from the credential key a provider (or [import source](./external.md#quick-capture-and-import)) declares in its catalog (`KIZUNASHELF_<UPPER_KEY>`), so a new credentialed provider needs no change here. Any non-empty variable overrides the built-in default compiled into official images. Only the web runtime reads these variables — the desktop and iOS apps store credentials in the OS keychain instead.

### Persistent data and caches

The mounted vault is the durable user data: Markdown entities, daily notes, downloaded assets, saved lists, and `KizunaShelf/config.yaml` all live there. Back up or version that folder as you would any other document library.

Two optional host paths stay deliberately outside the vault:

- `KIZUNASHELF_TOKEN_CACHE` stores derived provider OAuth tokens. The default is a temporary file; losing it only forces KizunaShelf to obtain another token.
- `KIZUNASHELF_INDEX_CACHE_DIR` stores a disposable parsed-file index that speeds cold starts for large vaults. It can be placed on a persistent container volume, but it is always safe to delete.

Neither path should be synchronized as part of the vault, and provider credentials should continue to enter the container as secrets or environment variables rather than files inside the vault.

### Logs

The server writes plain-text logs to stdout, so `docker logs` (or your compose/systemd unit's journal) is where they land. Colour codes are emitted only when stdout is a terminal, so captured logs stay clean.

At the default `info` level it stays quiet, reporting only what an operator needs to see:

- every library load from the vault, with how long it took and how many entities, relations, and diagnostics it produced — the number to watch if cold starts feel slow;
- every failed request, with the reason the client was given and the method and path that produced it;
- requests rejected before reaching a handler (a malformed query, a method a route does not accept), which indicate a client/server mismatch.

Routine misses — a request for an entity or asset that does not exist — are not warnings and stay at `debug`, along with an access log line per request and the library cache's reuse decisions. Turn those on with `RUST_LOG=kizunashelf=debug`:

```
INFO  request{method=GET path=/api/health}: reloaded the library from the vault entities=2 relations=0 diagnostics=0 elapsed_ms=26
WARN  request{method=POST path=/api/entities}: request rejected status=409 Entity file already exists
DEBUG request{method=GET path=/api/health}: vault listing unchanged; reusing the cached library
```

Nothing is written into the vault, and no log file is created or rotated by KizunaShelf itself — collecting and retaining the output is your container runtime's job.

### Health check

`GET /api/health` returns success after the server can load the configured vault. It can be used by a container health check or reverse proxy, but keep it behind the same access boundary as the app: its response includes library counts and a bounded list of diagnostics.

### Compression and caching

Responses are compressed with Brotli or gzip when the client accepts it, so a reverse proxy does not need to add compression of its own.

The app's hashed files under `/assets/` are cached by the browser for good, and everything else in the web build is revalidated on each visit, so an upgrade shows up on the next load without clearing any cache. Vault images are cached for an hour and then revalidated, unless [authentication](#authentication) is enabled, in which case the browser keeps no copy of them or of any other library data. If your proxy overrides `Cache-Control`, leave these paths alone.

### Multiple vaults

A web instance serves exactly one vault. To host more than one, run multiple instances — each with its own `KIZUNASHELF_VAULT_ROOT` and `PORT` (or its own container with its own vault mount and published port). The image is small.

## Authentication

KizunaShelf provides optional single-user password authentication for the web runtime. Desktop and iOS do not use it. Authentication is disabled when `KIZUNASHELF_AUTH_PASSWORD_HASH` is unset.

### Generate the password hash

Run the password helper from the published Docker image; no Rust toolchain or vault mount is needed. The command prompts twice without echoing the password, then prints an Argon2id hash:

```bash
docker run --rm -it ghcr.io/mudkipme/kizunashelf:latest kizunashelf-api hash-password
```

Pass the printed value to the server. Keep the single quotes: Argon2 hashes contain `$` characters that the shell would otherwise expand.

```bash
docker run -p 127.0.0.1:8787:8787 \
  -v /path/to/vault:/vault \
  -e 'KIZUNASHELF_AUTH_PASSWORD_HASH=$argon2id$v=19$m=19456,t=2,p=1$…' \
  ghcr.io/mudkipme/kizunashelf:latest
```

Successful login creates a secure, HTTP-only, same-site cookie. Sessions last at most 30 days and are held only in server memory, so restarting KizunaShelf signs every browser out. To end the current session manually, open `/_auth/logout` on your KizunaShelf host.

### Login throttling and your proxy

Failed logins are limited to five per minute **per client**, after which that client gets `429 Too Many Requests` until the minute is up. Other clients are unaffected — a single-password deployment has exactly one legitimate user, and a shared counter would let anyone who can reach the login form lock that user out by guessing badly on purpose.

Telling clients apart needs the real client address, and behind a reverse proxy every request arrives from the proxy. So when the connection comes from **loopback, a private network (RFC 1918 / ULA), a link-local address, or the carrier-grade-NAT range Tailscale uses**, KizunaShelf reads the client from `X-Forwarded-For` (falling back to `X-Real-IP`), walking past any further hops that are themselves inside that boundary. A request arriving straight from a public address is charged to that address whatever its headers claim, so the headers cannot be used to shed identity and out-run the throttle.

**What this means for your proxy config:** if it does not set `X-Forwarded-For` or `X-Real-IP`, every visitor shares one bucket and the limit is effectively global again. Nginx needs `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`; Caddy and Traefik set it by default. IPv6 clients are counted per `/64`, since one machine is routinely handed that whole range.

### Deployment boundary

- **Continue to use HTTPS.** The session cookie is deliberately marked `Secure`; terminate TLS at a reverse proxy and forward to KizunaShelf over a private or loopback connection.
- **Do not expose the application port directly to the internet.** Keep it bound to loopback (`HOST=127.0.0.1`, the default) or to a private container network. Authentication limits application access but does not provide TLS or network hardening.
- **Writes still default off for non-loopback hosts.** Set the write flags explicitly when the authenticated deployment should allow changes.
- The existing diagnostic-rich `/api/health` endpoint is authenticated too. When built-in authentication is enabled, an unauthenticated `GET /healthz` returns an empty `204 No Content` response for container and proxy health checks without exposing vault diagnostics.

For deployments that already have centralized identity, leave `KIZUNASHELF_AUTH_PASSWORD_HASH` unset and put KizunaShelf behind a reverse proxy that handles authentication. Any existing forward-auth solution works—for example:

- **[Authentik](https://goauthentik.io/)** — full identity provider with forward-auth/proxy support.
- **[Authelia](https://www.authelia.com/)** — authentication and authorization server designed to sit in front of a reverse proxy (Nginx, Traefik, Caddy).
- **[Tinyauth](https://tinyauth.app/)** — a lightweight option when you just want a simple login in front of the app.

A typical setup is: reverse proxy (Nginx / Traefik / Caddy) terminates TLS, delegates authentication to one of the above via forward-auth, and proxies the authenticated request to KizunaShelf on `127.0.0.1:8787`.
