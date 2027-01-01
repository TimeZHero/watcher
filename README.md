# watcher

A personal feed reader. It watches any RSS, Atom or JSON feed, GitHub releases and issues included, and can run a script per feed to discard or rewrite entries.

It runs on your Mac as one binary at `http://localhost:4747`, with no sign-in: only your own machine can reach it.

## Install

```bash
gh release download --repo TimeZHero/watcher --pattern 'watcher-macos-arm64.tar.gz' --output - | tar -xz
```

```bash
./watcher install
```

`install` starts the reader and keeps it running across logins. Open `http://localhost:4747`.

To check that a download was built by this repository's release workflow, before installing:

```bash
gh attestation verify watcher-macos-arm64.tar.gz --repo TimeZHero/watcher
```

- **Update**: the app looks for a newer release once a day and then shows an Update button at the top; "Check for updates" in the menu beside it looks right away. A download must match its published checksum and, when `gh` is installed and signed in, its build attestation. Version 1.1.1 and older have no button: download the newer release and run `./watcher install` again.
- **Stop**: `~/Library/Application\ Support/watcher/bin/watcher uninstall`.
- **Data**: `~/Library/Application Support/watcher`. Delete the folder to start over.

## Use

- **Add a feed** on the Feeds page: a feed address, or a GitHub repository as `owner/repo` (its releases by default, or every tag).
- **Follow an issue**: paste the address of a GitHub issue or pull request, or `owner/repo#123`. A new entry appears when it is closed, merged or reopened; comments are ignored.
- **Folders**: type a folder name when adding or editing a feed. Folders open and close in the sidebar and on the Feeds page.
- **Private feeds**: "This feed needs a sign-in" takes a username and password, a bearer token or a custom header. Https only; credentials are not part of an export.
- **Refresh**: feeds refresh on their own every 6 hours; the Refresh buttons do it now. A feed that could not be reached (the Mac was asleep or offline) is tried again every minute, and shows a warning only after an hour.
- **Pause** a feed from its menu to stop refreshing it without removing it.
- **Import and export** the list of feeds as a JSON file, from the top of the Feeds page.
- Each feed keeps its 10 newest entries.

### Scripts

A feed can have a [Rhai](https://rhai.rs/book/) script, on its Edit page. It runs once per entry: `false` discards the entry, and assigning `entry.title`, `entry.url`, `entry.author` or `entry.content` changes what is stored. The Edit page lists every field a script can use with its value in the newest entry, and suggests fields and methods with their result as you type. **Preview** shows the result before saving.

```rhai
// Skip pre-releases
!entry.prerelease && !entry.title.to_lower().contains("-rc")
```

### MCP server

An agent can manage the feeds through `watcher mcp:serve`:

```bash
claude mcp add --scope user watcher -- "$HOME/Library/Application Support/watcher/bin/watcher" mcp:serve
```

## Development

Needs Docker and the shared `caddy` proxy.

```bash
cp .env.example .env
```

```bash
WWWUSER=$(id -u) docker compose up -d
```

```bash
docker compose exec app cargo run -- key:generate
```

- App: `https://watcher.localhost` (the first start compiles; follow it with `docker compose logs -f app`)
- Demo data: `docker compose exec app cargo run -- db:seed`
- Tests: `docker compose exec app cargo test -j 2`
- Lint: `docker compose exec app npm run lint`
- Release: push a `v*` tag; GitHub Actions builds, tests, attests and publishes the macOS binary.

## Credits

Inspired by [ylynfatt/release-watchlist](https://github.com/ylynfatt/release-watchlist). Built on [Laravel for Rust](https://github.com/laravel/rust).
