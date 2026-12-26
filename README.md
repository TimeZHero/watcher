# watcher

A personal feed reader on [Laravel Rust](https://github.com/laravel/rust) (framework 0.5, beta), started from `laravel-starter-rust`. It watches any RSS, Atom or JSON feed, GitHub releases included, and runs an optional script per feed to discard or rewrite entries.

It runs on your own Mac as one binary that is always on, at `http://localhost:4747`. There is no sign-in: it listens on the loopback address only, so nothing outside your machine can reach it.

## Install

Download the latest release and install it. The repository is private, so the GitHub CLI does the download:

```bash
gh release download --repo TimeZHero/watcher --pattern 'watcher-macos-arm64.tar.gz' --output - | tar -xz
```

```bash
./watcher install
```

`install` copies the binary into its data folder, starts it, and registers it with macOS so it starts at every login and restarts if it stops. Open `http://localhost:4747`.

- **Update**: download the newer release and run `./watcher install` again. Feeds and entries are kept.
- **Stop**: `~/Library/Application\ Support/watcher/bin/watcher uninstall`. Your data stays.
- **Data**: `~/Library/Application Support/watcher` holds the database, the app key and a week of logs. Delete the folder to start over.
- A binary downloaded with a browser instead is quarantined by macOS; clear that with `xattr -d com.apple.quarantine watcher`.

To try it without installing, run `./watcher` and stop it with Ctrl+C.

## Releasing

Pushing a tag that starts with `v` builds the macOS binary on GitHub Actions and publishes it as a release:

```bash
git tag v0.1.0
```

```bash
git push origin v0.1.0
```

The binary carries the built pages inside itself; a release is that one file.

## Development

Needs Docker and the shared `caddy` proxy. No Rust or Node on the host.

Once per machine, create the crate cache every Laravel Rust project shares:

```bash
docker volume create cargo-registry
```

Then:

```bash
cp .env.example .env
WWWUSER=$(id -u) docker compose up -d
docker compose exec app cargo run -- key:generate
```

The first start compiles the app and builds the pages; follow it with `docker compose logs -f app`.

- App: `https://watcher.localhost`
- Rust changes restart the server; page changes are rebuilt in about a second. Reload the browser to see either.
- Database: `storage/app/database.sqlite`. Delete the file to start over; the next start migrates it again.

For demo data, `docker compose exec app cargo run -- db:seed` adds four feeds: two GitHub release feeds (one with a script), an example news feed, and one unreachable address that shows the error state.

## Feeds

Add a feed on `/feeds`:

- A feed URL, such as `https://feed.laravel-news.com/`.
- A GitHub repository as `owner/repo` or its page URL. The form then offers what to collect:
  - **Releases** (the default): the versions the repository published, through GitHub's public API, without a token.
  - **Tags**: every tag, whether or not it was published as a release.
  - A repository that never published a release is watched through its tags on its own.
  - The choice can be changed later on the feed's edit page; entries you already read stay read.

GitHub allows 60 unauthenticated requests an hour from one address, and every refresh of a repository is one of them. The automatic refresh barely touches that; refreshing by hand many times in an hour can. Past the limit, a feed shows that the limit is used up and catches up later.

An address that does not serve a feed at that moment is refused. So is an internal or private address (`localhost`, `10.x`, `192.168.x` and the like), also when a public name resolves or redirects to one. A feed is refreshed on its own once 6 hours have passed since its last refresh, on demand with the **Refresh** buttons (all feeds from the top of either page, one feed from its row), or with:

```bash
docker compose exec app cargo run -- feeds:refresh
```

A feed that cannot be fetched keeps its entries and shows the error on `/feeds` and a `!` in the sidebar.

Each feed keeps only its 10 newest entries. On every refresh the older ones are deleted, read or not.

A feed can be **paused** from its menu on the Feeds page: it keeps its entries but is skipped by the automatic refresh and by "Refresh all" until you resume it.

## Import and export

At the top right of the Feeds page:

- **Export** downloads `watcher-feeds.json`: every feed's address, title and script. Entries and read state are not in it.
- **Import** asks for such a file and starts as soon as you pick it. It adds the feeds you do not watch yet and gives the ones you do the file's title and script. It never removes a feed, so importing the same file twice changes nothing.

```json
{ "feeds": [{ "url": "https://api.github.com/repos/laravel/framework/releases", "title": "Laravel", "script": "!entry.prerelease" }] }
```

`title` and `script` are optional, and `url` also takes `owner/repo`.

## MCP server

`watcher mcp:serve` is a [Model Context Protocol](https://modelcontextprotocol.io) server on standard input and output, so an agent can be told "watch this and drop the betas".

Register the installed binary once, for every folder:

```bash
claude mcp add --scope user watcher -- "$HOME/Library/Application Support/watcher/bin/watcher" mcp:serve
```

It works on the same database as the reader, whether or not the reader is running. While developing, `.mcp.json` in this folder points Claude Code at the container instead.

Tools: `list_feeds`, `add_feed`, `preview_script`, `update_feed`, `remove_feed`, `refresh_feeds`, `list_entries`, `export_feeds`, `import_feeds`. They apply the same checks as the pages.

## Scripts

Each feed can have a [Rhai](https://rhai.rs/book/) script, edited on the feed's **Edit** page. It runs once for every entry the feed serves, on every refresh.

- End with, or `return`, `false` to discard the entry. Anything else keeps it.
- Assign to `entry.title`, `entry.url`, `entry.author` or `entry.content` to change what is stored.
- Read `entry.categories` (a list), `entry.prerelease` (true only for a GitHub pre-release), `entry.published_at` (ISO 8601 text), `feed.title` and `feed.url`.

```rhai
// Skip pre-releases and tag what is left
let title = entry.title.to_lower();
if title.contains("-rc") || title.contains("beta") {
    return false;
}
entry.title = `[${feed.title}] ${entry.title}`;
```

- **Preview** runs the unsaved script against what the feed serves right now and lists what it would keep and discard, without saving.
- Saving a changed script refreshes the feed at once. Entries the script now discards are deleted, as long as the feed still serves them.
- A script that does not compile is refused. A script that fails while running stops that refresh and shows the error on the feed.
- The script has no access to files, the network or other feeds, and is limited to 200,000 operations per entry.

## Checks

```bash
docker compose exec app cargo test -j 2
docker compose exec app npm run lint
```

`-j 2` keeps the linker from running out of memory: every test file is its own binary.

## The shared crate cache

`cargo-registry` is a download cache, not a shared set of dependencies. It is the container equivalent of `~/.cargo/registry`.

- What a project compiles is decided only by its own `Cargo.toml` and `Cargo.lock`.
- It only grows. Deleting the volume is safe: the next build downloads what its lock file needs.
- `docker compose down -v` does not delete it, because it is `external`.
