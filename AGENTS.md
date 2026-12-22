# Laravel for Rust Application

This is a full-stack Laravel for Rust application with an Inertia + React + TypeScript + Tailwind frontend.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`, `api.rs`, `channels.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — Database migrations.
- `resources/js/pages/` — Inertia React page components.
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`
- Typecheck frontend: `npm run types:check`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Build frontend assets: `npm run build` (or `npm run build:ssr` for SSR)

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
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `ai-sdk` — AI agents, tools, structured output, streaming chat, conversations, embeddings, media generation, classification, and AI fakes.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + React + TypeScript pages, forms, shared props, and Vite Plus assets.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.

## Project notes

Infrastructure is a port of [laravel-production-ready](https://github.com/TimeZHero/laravel-production-ready) to Laravel Rust; `docs/laravel-production-ready-port.md` maps every page of the guide to what this repo does.

- Run everything in the `app` container (`docker compose exec app cargo …`): there is no host toolchain, and `target/` plus the crate registry are Linux-only named volumes.
- The crate registry is the external volume `cargo-registry`, shared by every project on the machine so a copied project downloads nothing. Keep it `external`: `docker compose down -v` would delete a project-owned volume.
- `.env` stays stock: `compose.yaml` injects URLs and hosts, and real environment variables win over `.env`.
- No published ports, by design: the shared `caddy` proxy routes `https://<folder>.localhost`. Never add `ports` as a fallback.
- Every scheduled task chains `.on_one_runner()` (callbacks also need `.name(...)`): there is no global switch, and deploys overlap two schedulers.
- `trust_proxies(["*"])` is deliberate: containers are only reachable through the proxy.
- The production binary is copied to `/usr/local/bin/app` inside the same `RUN` as the build, because `target/` is a cache mount.
- Dependency cooldown is 1 day (`.cargo/config.toml` `global-min-publish-age`, `.npmrc` `min-release-age`). Cargo has no per-crate exemption: a same-day framework upgrade, only when the owner asks for it, is `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update laravel-rust --precise <version>`, never a config change.
- The skeleton's GitHub Actions workflow and Dependabot config were removed: this project has no CI on GitHub.
- `src/smtp.rs` is a temporary SMTP transport (the framework ships none) so local mail reaches Mailpit at `mail.internal`. It has no TLS or authentication: never select `MAIL_MAILER=smtp` in production. Delete it as the README describes once the framework ships SMTP.
- The app reaches Mailpit as `mail.internal`, never `mail`: the bare service name also resolves to other projects on the shared `caddy` network.
- Tests force `MAIL_MAILER=log` (framework testing defaults), so they never deliver to Mailpit.
