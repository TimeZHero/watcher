# watcher

Stock [Laravel Rust](https://github.com/laravel/rust) app (framework 0.5, beta) set up after [laravel-production-ready](https://github.com/TimeZHero/laravel-production-ready). See [the port report](docs/laravel-production-ready-port.md).

## Local setup

Needs Docker and the shared `caddy` proxy from the guide's Local Domains page. No Rust toolchain on the host.

Once per machine, create the crate cache every Laravel Rust project shares:

```bash
docker volume create cargo-registry
```

Then, per project:

```bash
cp .env.example .env
WWWUSER=$(id -u) docker compose up -d
docker compose exec app cargo run -- key:generate
```

The first start compiles the app; follow it with `docker compose logs -f app`.

- App: `https://<folder>.localhost`
- Mailpit: `https://mail.<folder>.localhost`

## Starting a new project from this one

Copy the folder, `node_modules/` included. Crates come from the shared volume, so nothing is downloaded, only compiled.

```bash
cp -R ~/personal/laravel-starter-rust ~/personal/my-app
cd ~/personal/my-app && rm -rf .git && git init -b main
WWWUSER=$(id -u) docker compose up -d
docker compose exec app cargo run -- key:generate
```

- `rm -rf .git` drops this repo's history and its `origin`.
- `key:generate` replaces the `APP_KEY` copied with `.env`.
- The domain follows the folder name: `https://my-app.localhost`.

## The shared crate cache

`cargo-registry` is a download cache, not a shared set of dependencies. It is the container equivalent of `~/.cargo/registry`, which every Rust project on a machine already shares.

- It stores crate archives and sources per name and version; several versions of a crate sit side by side.
- What a project compiles is decided only by its own `Cargo.toml` and `Cargo.lock`. Adding or upgrading a crate in one project changes nothing in another.
- It only grows. Deleting the volume is safe: the next build downloads what its lock file needs.
- Two projects resolving at the same moment wait on a file lock for a few seconds.
- `docker compose down -v` does not delete it, because it is `external`.
- `cargo install` writes binaries inside each container, not to this volume.

## Checks

```bash
docker compose exec app cargo test
docker compose exec app npm run lint
```

## Temporary SMTP transport

Laravel Rust has no SMTP transport yet, so `src/smtp.rs` adds a small one (plain SMTP, no TLS, no authentication) only so local mail lands in Mailpit.

**Remove it as soon as `laravel-rust` ships an SMTP transport:**

1. Delete `src/smtp.rs` and its `pub mod smtp;` line in `src/lib.rs`.
2. Delete `src/config/mail.rs` and its line in `src/config/mod.rs` (or keep only mailers you added yourself).
3. Remove the `with_services` block and the two `smtp` imports from `src/app.rs`.
4. Remove `lettre` from `Cargo.toml` and run `cargo update lettre` so it leaves `Cargo.lock`.
5. Point `MAIL_MAILER`, `MAIL_HOST` and `MAIL_PORT` in `compose.yaml` and `.env.example` at the framework's own SMTP settings.
