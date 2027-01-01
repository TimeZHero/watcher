# Laravel for Rust Application

This is a Laravel for Rust application with Inertia and React pages, built by Vite, and a plain stylesheet.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware.
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/actions/` — Domain operations shared by handlers, commands and the schedule.
- `src/support/` — Feed parsing, feed credentials, the script sandbox, HTML sanitizing and the public-address guard.
- `src/mcp.rs` — The MCP server behind `mcp:serve`.
- `database/migrations/` — Database migrations.
- `resources/js/` — React pages (`pages/`) and components by atomic level (`components/atoms|molecules|organisms`); `resources/css/app.css` — the stylesheet; `resources/views/app.html` — the Inertia root view.
- `src/standalone.rs`, `build.rs` — What makes a release binary self-contained.
- `.github/workflows/release.yml` — Builds the macOS release when a `v*` tag is pushed.
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Lint and type-check the pages: `npx vp check` and `npx tsc --noEmit` (`npm run lint` runs everything)
- Test the page helpers: `npx vp test run` (`npm test`)
- Format Rust: `cargo fmt`

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, two-factor authentication, personal access tokens, password confirmation, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `ai-sdk` — AI agents, tools, structured output, streaming chat, conversations, embeddings, media generation, classification, and AI fakes.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Inertia pages, forms, shared props and flash data.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.

## Project notes

Domain terms are in `CONTEXT.md`.

- Not hosted anywhere, by decision: Docker is the development environment and a macOS release binary is how the app is used. The only CI is `.github/workflows/release.yml`, which runs on `v*` tags; do not add other workflows, a production image or deployment config unasked.
- One container, SQLite at `storage/app/database.sqlite` for data, sessions and cache. No queue worker and no scheduler process run: `QUEUE_CONNECTION=sync`, so never dispatch work that must not block the request, and recurring work is a tick inside the server (`with_ticks` in `src/app.rs`).
- Run everything in the `app` container (`docker compose exec app cargo …`): there is no host toolchain, and `target/` plus the crate registry are Linux-only named volumes.
- `cargo test -j 2`, not plain `cargo test`: each test file links its own binary and parallel links get OOM-killed in the container.
- The crate registry is the project's own volume (`sail-cargo-registry`), a temporary stand-in for the machine-wide external `cargo-registry` volume while the owner's connection is slow. `docker compose down -v` deletes it and the next build downloads every crate again, so avoid `-v`.
- No published ports in development, by design: the shared `caddy` proxy routes `https://watcher.localhost`. Never add `ports` as a fallback. `trust_proxies(["*"])` is deliberate for the same reason, and only for debug builds: a release binary has no proxy, and trusting `X-Forwarded-Host` there would let a web page defeat the host check that stops DNS rebinding.
- Node is a build tool only: it restarts the server on changes and builds the pages. Nothing in a release runs Node. Styles are plain CSS (no Tailwind), and fonts are the system stack.
- Development uses `vp build --watch`, not the Vite dev server: no hot reload, by choice, so pages load exactly as in a release, the Content-Security-Policy needs no development exceptions and the proxy needs no second host. Reload the browser after a change.
- The `content_security_policy` middleware allows only the app's own bundled script and stylesheet, because entry content is third-party HTML. So: no inline `<script>`, no React `style` prop, and nothing that injects a `<style>` element (Inertia's progress bar is off for that reason).
- Entry content is sanitized once, when stored (`support::html::sanitize`), and rendered with `dangerouslySetInnerHTML`. Any new write path to `entries.content` must sanitize too. The script runs before sanitizing, never after.
- A GitHub repository (`owner/repo`) collects releases by default: `https://api.github.com/repos/{owner}/{repo}/releases`, unauthenticated, published releases only, no token by decision (60 requests an hour per IP, one per repository per refresh). The request adds `?per_page=10` (`Repository::request_url`), as many as a feed keeps: the default 30 can weigh over 20 MB. The stored address stays without it. A script therefore sees the 10 newest releases only. Collecting tags instead means GitHub's `releases.atom`, which lists every tag. What a feed collects is read from its address (`github_releases::watched`); there is no column for it.
- A repository with no published release is watched through its tags even when releases were asked for (`actions::feeds::watch`), and the caller is told (`tags_instead`). Keep the fallback: without it the feed would stay empty forever.
- Moving a feed between releases and tags (`actions::feeds::edit` with `collects`, carried out by `carry_out`) re-identifies stored entries by their page URL, which both addresses share, and deletes the ones the new address does not serve. Do not replace it with a plain address change: read state would be lost and tag-only entries would crowd releases out of the 10 kept.
- A release's `guid` is its page URL, the same value the tags feed stores as the entry link. The 2026-12-23 migration relies on it to keep read state; do not change it.
- A GitHub issue (`support::github_issues`) is a feed with one item, the status it has now, built from the single-issue API. The events API is not used on purpose: it is oldest first and paginated, so it costs several requests on a busy issue. Two changes between two refreshes therefore show only the last one.
- GitHub does not date a reopening, and does not report one at all for a pull request, so `github_issues::follow` compares an open issue with its newest stored entry. Keep that step before the script runs: without it every comment on a reopened issue would be a new entry.
- A folder is only a name on the feed (`feeds.folder`), no table: it appears with its first feed and goes with its last. `actions::feeds::folder_named` reuses an existing name whatever its case; every write to the column must go through it.
- A feed's script is Rhai in a sandbox (`support::feed_script::engine`): module loading and `eval` are off and work per entry is bounded. Keep those limits when changing the engine. `rhai` is built without `sync`, so the engine must not be held across an `.await`.
- Feed addresses may contain private tokens: log `feed_document::host(url)` or the feed id, never the URL.
- No sign-in, by the owner's decision: no users table, no auth middleware, inputs are `#[validate(anyone)]`. Do not add authentication back unasked; it must come back before the app is reachable from a network (`security/threat-model.json`).
- Feed requests refuse internal and private addresses. The check lives in the transport (`support::public_address::guard`: own DNS resolver plus redirect policy), not only on the typed URL. Every new outgoing request to a user-supplied address must go through `feed_document::fetch` or that guard.
- `guard` is applied per request with `configure_transport`, which builds a connection pool each time. Deliberate: a shared dedicated `Client` is not isolated between test applications.
- `mcp:serve` owns stdout: only JSON-RPC lines may be written there. Never `println!` or `console.line` in code it reaches, and keep `LOG_CHANNEL` off `stdout`.
- The MCP server is hand-written JSON-RPC in `src/mcp.rs` (the framework has none). Its tools and the handlers call the same functions in `actions::feeds`; put new rules there, not in either caller.
- Each feed keeps its 10 newest entries (`actions::feeds::ENTRIES_PER_FEED`), by the owner's choice, to keep the database small. Pruning runs inside every store, not on a schedule, and deletes unread entries too.
- Import never deletes feeds, and creates new ones without fetching first, so an unreachable address is imported and shows its error.
- Dependency cooldown is 1 day (`.cargo/config.toml` `global-min-publish-age`, `.npmrc` `min-release-age`). Cargo has no per-crate exemption: a same-day framework upgrade, only when the owner asks for it, is `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update laravel-rust --precise <version>`, never a config change.
- Feeds refresh on their own only when 6 hours passed since their last refresh, by the owner's choice; the Refresh buttons are the way to get news sooner. The tick checks every minute and compares with the clock (`actions::feeds::refresh_due`), so a laptop that slept catches up. Do not shorten the 6 hours unasked.
- A release build (`cfg!(not(debug_assertions))`) is self-contained and a debug build never is: `build.rs` embeds `public/build`, the favicon and `resources/views` only in the release profile, and `standalone::prepare` unpacks them into the data folder, moves the process there and sets the environment defaults before the application boots. A release build fails without `npm run build` first.
- `standalone::prepare` must stay the first thing in `main`: it changes environment variables, which is only sound while the process has one thread.
- A release binary downloaded with a browser is quarantined by macOS (it is unsigned): `xattr -d com.apple.quarantine watcher`. `gh release download` avoids it.
- A release binary listens on `127.0.0.1:4747` only. The loopback bind is what makes "no sign-in" acceptable; never default `SERVER_HOST` to anything else.
- A release binary runs its own `key:generate` and `migrate` as child processes with stdout closed, because `mcp:serve` owns stdout. Keep any new start-up work off stdout too.
- A message for the next page is `handlers::notify` (Inertia flash `notice`), not `Redirect::with`: session flash never reaches a React page.
- The live values beside the script come from `feeds.sample` (the newest item as served, stored by every `apply` before the script runs; without one, the newest stored entry, which knows neither `categories` nor `prerelease`) through `POST /feeds/{feed}/script-trial`. A trial runs on every pause in typing, so it must never fetch the feed. The expression under the cursor is found in the page (`resources/js/script.ts`) and evaluated alone, so it cannot see the script's own `let` variables: accepted, they show as an error.
- The popup at the script's cursor is placed by measuring a hidden copy of the text (`.script-mirror`), which must keep the textarea's font, padding and wrapping. It is positioned through `element.style` from an effect, which the Content-Security-Policy allows; a style attribute is not. The methods it offers are a hand-picked list in `feed_script` (`TEXT_METHODS`, `LIST_METHODS`), each proven to exist by a test.
- `FolderPicker` counts nothing typed until an option is picked, and creating a folder is an option of its own, so a typo never makes a folder.
- `ScriptInputs.tsx` and the MCP `INSTRUCTIONS` list what a script can read; update both with `feed_script::entry_map` and `apply_changes`.
- The script preview answers with a redirect to the edit page and flash data, not a page: rendering a page from the POST would leave the browser on an address that cannot be reloaded.
- Every button is the `Button` atom (or `buttonClass` for the file-picker label); a new look is a new variant there, never classes at the call site. Colours are semantic tokens at the top of `resources/css/app.css` (`--primary`, `--secondary`, their `-hover`/`-soft`/`--on-*` partners, `--danger`, surfaces), each one `light-dark(light, dark)`; never write a raw colour, a `prefers-color-scheme` rule or a `[data-theme]` rule in a component.
- Marking one entry read is a partial reload (`only: ['feeds', 'total_unread']`), and the entries page keeps every entry marked in this view in the list (`withMarked`) even when a later reload no longer serves it. Deliberate: otherwise the entry being read would vanish from the unread list, on the click or on the next live reload.
- `resources/js/github.ts` repeats the server's "is this a GitHub repository" check only to show the releases/tags choice while typing; the server (`actions::feeds::feed_url`) decides.
- A busy `Button` swaps its icon for the `spinner` icon; do not animate the button's own icon.
- An entry row: the title is the link to the article (new tab), the rest of the row is one stretched button that shows the details, and the read mark is the dot on the right. No chevron or separate link icon, by the owner's choice.
- The light/dark switch sets `data-theme` on `<html>` (which only flips `color-scheme`) and remembers the choice in `localStorage`; with no choice the page follows the system. It is applied in `app.tsx` before the first render, not in an inline script (CSP).
- What concerns the app itself (theme, version, updates) lives in the header's `AppMenu`, not in a page or a footer, by the owner's choice; the Update button joins the header only while there is an update.
- The browser stores two things, both in `localStorage`: the theme and the folders closed (`resources/js/folders.ts`). Closed ones are stored, so a new folder starts open.
- A paused feed (`feeds.paused_at`) is skipped by the tick and by "Refresh all" only. Refreshing it by name, editing its script and moving it between releases and tags still fetch it, because the owner asked for that feed. Resuming refreshes it at once.
- A watchlist file carries `paused`; a file without it (older exports) leaves each feed's pause state alone (`folder` works the same way, and an empty one means no folder), and a feed imported paused is not fetched.
- A feed row's actions live in `Menu`; rows of `.list` must not clip (`overflow: hidden`) or the menu is cut off.
- Whatever is the current choice in a set (feed in the sidebar, tab, page number) uses `--selected`/`--on-selected` and nothing else; the owner picked a solid primary in light mode and the soft one in dark mode.
- Notices are a `Toast` fixed to the corner: it must never take space in the page, and it hides itself after a few seconds unless it is a failure.
- Every link that leaves the app opens a new tab (`Button target="site"`, entry titles, and `target="_blank"` forced on links in stored entry content by `support::html::sanitize`).
- Row actions (pause, resume, one feed's refresh) reload only the prop they change (`useRequest` `only`), so the page does not jump.
- `Referrer-Policy` is `same-origin`, not `no-referrer`: `Redirect::back` needs the Referer to return to the page an action was started from (without it every action lands on `/`). Do not tighten it.
- Open pages stay current through `useLiveData` (in `Layout`): once a minute, only while the tab is visible, it fetches `GET /pulse` (feed count, the newest `feeds.updated_at`, the running version and the available update) and reloads the page's props only when that stamp changed. No websockets and no timed full reloads, by the owner's choice to keep resource use minimal. Anything else that should show up live must touch a feed row or join the stamp.
- Anything shown relative to the present (day headings, "5 minutes ago") reads the time from `useNow`, one shared clock that ticks every minute while the tab is visible; never call `Date.now()` while rendering. Day headings count calendar days in the reader's timezone.
- The favicon is `public/favicon.svg`; `public/favicon.ico` is a 64px PNG copy of it for browsers that ask for that name. Change both together, and both are listed in `build.rs` `BUNDLED`.
- A feed fetch has two time limits: the client's 15 s restarts with every chunk of a streamed body, so `feed_document::fetch` also caps the whole fetch (`MAX_FETCH_TIME`). Keep both.
- The `entries` prop of the entries page is `inertia::lazy`: marking an entry read reloads only `feeds` and `total_unread` and must not run the list query.
- Page tests (`resources/js/*.test.ts`) cover pure helpers in the Node environment; there is no DOM test library, by choice, to avoid new dependencies. Browser globals a helper needs are stubbed in the test.
- Code that only runs in a release build (`standalone::prepare`, `install`) cannot be reached by tests: keep its logic in small functions that take their inputs (`data_folder`, `unpack`, `has_key`, `agent_definition`) and test those.
- Rust coverage has no installed tool: build the tests with `RUSTFLAGS="-C instrument-coverage"` into a separate `--target-dir` and report with `llvm-profdata`/`llvm-cov` from `rustup component add llvm-tools`. Delete that target dir before each measurement: binaries left from an earlier build are counted too and drag the figure down.
- A refresh sends the feed's stored `etag`/`last_modified` and a 304 answer skips parsing and storing (`Refresh::Unchanged`). They are saved only together with the entries they stand for (`apply`), and cleared when the script changes, because the stored entries then no longer match. Any new way to change which entries a feed keeps must clear them too.
- Unauthenticated GitHub API requests answered 304 still count against the 60 an hour (measured); conditional requests save the download and the writes, not the quota.
- `actions::feeds::edit` is the one place a feed's title, script and releases/tags choice are saved, and it fetches at most once whatever changed: it checks the script and fetches the new address before writing anything. Do not split it back into separate calls from a handler or tool.
- `standalone::FORCED` (`APP_ENV`, `APP_DEBUG`, `SERVER_HOST`) overrides the environment in a release, because no sign-in is only safe in production mode on loopback. Only the port and the data folder are the user's to change.
- Feed credentials (`support::feed_credentials`: Basic, Bearer or one custom header) live encrypted in `feeds.credentials` and never leave the server: pages get `has_credentials`/`auth_kind`, MCP gets `authenticated`, the watchlist export carries nothing. Never add them to a prop, a tool answer, the export or a log line.
- `feeds.credentials` is a plain text column sealed by hand, not an `Encrypted<T>` model field, on purpose: with the model type one unreadable value (a changed `APP_KEY`) fails every feed query, while now only that feed's refresh fails and says so.
- Credentials are sent only to `https://` addresses, and a request that carries them follows redirects only within the same scheme, host and port (`public_address::guard_within_site`): reqwest drops `Authorization` on a cross-site redirect but not a custom header.
- A form never gets stored credentials back, so an edit with the stored kind and every credential input empty means "keep" (`Parts::change`). An MCP call has no form: `auth` left out keeps, `auth` given replaces in full, `kind: none` removes.
- A custom credential header may not be one the request sets itself or that changes where it goes (`RESERVED_HEADERS`); extend that list when the fetch starts sending a new header.
- Changing credentials clears the stored validators like a script change does, because another identity may be served other entries.
- `actions::feeds::watch` fetches a new feed once, with its script and credentials already applied; do not go back to "watch, then edit".
- The release workflow attests the archive and verifies that attestation before `gh release create`, so a release never exists without a valid one. Both steps are skipped while the repository is private (GitHub attests public repositories only on this plan); do not remove the condition or the verify step.
- Seed data and fixtures use neutral example feeds. The owner's own watchlist must not appear in the repository: no real watchlist in seeders, docs, tests or examples.
- 401, and 403 when credentials were sent, are reported as a sign-in problem (`FeedError::SignInNeeded`, `CredentialsRefused`) and stored in `last_error` like any other failed refresh.
- `vite-plus` and the `vite` alias (`@voidzero-dev/vite-plus-core`) are pinned as a pair; upgrade both to the versions one `vite-plus` release names, and regenerate `package-lock.json` if npm reports a peer conflict.
- `feed-rs` stays on 2.x: 3.1 turns a tag an Atom entry only writes about (`Vec<T>`) into a real tag, which sanitizing then deletes, and its author closed the report as intended (feed-rs issue 341). Upgrade only once `a_tag_an_atom_entry_writes_about_stays_text` passes unchanged. Entry ids were the same in both versions on 22 real feeds.
- `.mcp.json` names the dev build in the container `watcher`, the same name as the owner's installed app at user level, and the project entry wins: in this project the `watcher` tools read and write the dev database. To reach the installed app from here, run its binary (`~/Library/Application Support/watcher/bin/watcher mcp:serve`) directly.
- A refresh that fails because the address could not be reached (`FeedError::Unreachable`) may be the machine's fault (asleep, awake before its network), so `feeds.unreachable_since` is set and the tick tries the feed again every minute for an hour, then every 5 minutes. A refresh the clock started stays silent for that hour (`last_error` untouched); one the owner asked for shows the failure at once. Any other outcome clears the column. Do not put a failure the server answered with (a status, not a feed) on this path.
- A fetch reads at most 20 MB in at most 60 s (`MAX_BODY_MEGABYTES`, `MAX_FETCH_TIME`), 8 feeds at a time (`CONCURRENT_REFRESHES`): a GitHub releases answer lists every asset of every release and is 7 MB for 10 releases of an asset-heavy repository. Raising any of the three raises the memory a refresh can take (their product), so weigh them together.
- `install` retries `launchctl bootstrap` for up to 10 s: `bootout` returns before the old agent has stopped, and a `bootstrap` in that window fails with "Bootstrap failed: 5", which left the app stopped after an update. Keep the retry.
- The app updates itself only when the owner presses Update (`actions::updates`): the daily check just finds the release. No fully automatic install, and nothing to install on the Mac for it, both by the owner's choice.
- An update comes over https from this repository's releases and must match the `.sha256` published beside it. When `gh` is installed and signed in it must also be attested (`support::gh`): the checksum is looked up before the download, and the file is verified after it, because only then can the signature be checked. A `gh` that is there but cannot tell refuses the update; a missing or signed-out one is skipped, by the owner's choice.
- `gh` is looked for at fixed paths (launchd's `PATH` has neither) and runs without the app's environment, which holds `APP_KEY`.
- An update restarts the app by stopping its own process, which launchd (`KeepAlive`) starts again. Never run `watcher install` from the server: its `launchctl bootout` stops the server and its children before anything can load the agent again. A change to the launch agent's definition therefore reaches users only through a manual `install`.
- Before replacing the binary, the update runs the new one with `list`. The child inherits `WATCHER_PREPARED`, so it must stay a command that touches neither the data folder nor the database.
- The update check's repository and the archive name are written in `actions::updates` and in `.github/workflows/release.yml`; change both together, and keep release tags `vN.N.N`, the only form the check accepts.
