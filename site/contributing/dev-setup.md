# Dev setup

## Build & test

```sh
cargo build
cargo test
```

The default test run uses `FakeClient` (`src/app/fake.rs`,
`#[cfg(test)]` only) — a scripted `AnkiClient` impl — so it needs no
running Anki instance.

## Live tests

`tests/live.rs` is gated behind the `live` feature and talks to a
*real* AnkiConnect on `http://127.0.0.1:8765`:

```sh
cargo test --features live --test live -- --nocapture
```

Run this only with Anki open and AnkiConnect installed; it will fail
fast (`Anki must be running with AnkiConnect`) otherwise.

## Worktrees

Isolated feature work happens under `.worktrees/` (git-ignored):

```sh
git worktree add .worktrees/<branch-name> -b <branch-name>
```

## Config while developing

tanki reads `~/.config/tanki/config.toml` at runtime — copy
`config.example.toml` there to exercise custom keybindings or styles
locally; see [Configuration](/guide/configuration).

## This docs site

```sh
pnpm --dir site install
pnpm --dir site docs:dev      # local preview
pnpm --dir site docs:build    # static build (what CI deploys)
```
