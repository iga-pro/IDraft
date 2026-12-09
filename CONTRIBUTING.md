# Contributing to IDraft

Thank you for helping! Issues and pull requests are welcome in English or Russian.

## Rules

1. **Do not break existing features.** New code may be as big as needed, but
   everything that worked must keep working. Run all checks before a PR.
2. **Every action is a command.** Anything that changes a project is a
   command in `crates/idraft-core` with JSON schemas and a description. The
   UI, hotkeys, MCP and plugins only call commands. This keeps "anything a
   person can do, an agent can do" true.
3. **No stubs in finished code.** If something is not done, write it in
   `STATUS.md`, not as a `TODO` in a feature that claims to work.
4. **No hard-coded UI text.** Add every string to all three files in
   `apps/desktop/src/i18n/locales/` (en, ru, zh-CN). Tests fail otherwise.
5. Small commits in [Conventional Commits](https://www.conventionalcommits.org/)
   style (`feat:`, `fix:`, `docs:` …), in English.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm lint
pnpm test
pnpm tauri build --debug --no-bundle && ./target/debug/idraft --selftest
xvfb-run -a pnpm e2e          # Linux, see e2e/README.md
```

CI runs all of them on Windows and Linux.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how things fit together.
