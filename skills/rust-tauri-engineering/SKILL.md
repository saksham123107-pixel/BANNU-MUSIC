# Rust + Tauri Engineering

## Purpose
Keep the Rust core modular, testable and honest about failure, and keep the Tauri
boundary thin.

## When to use
Adding or changing a command, a provider, the database, caching, or anything in
`src-tauri/`.

## Required workflow
1. Put logic in the module that owns the concern (`providers/`, `aggregator.rs`,
   `db.rs`). `commands.rs` translates arguments and delegates.
2. New command: add it to `commands.rs`, register it in `lib.rs`, add the typed
   wrapper in `src/lib/ipc.ts`, **and** add a fixture to `src/dev/mock.ts`.
3. Run `cargo test` via CI. There is no local Rust toolchain — a green
   `Rust checks & tests` job is the only proof it compiles.
4. Update the dev fixture in the same commit, or `npm run dev` breaks.

## Engineering rules
- **Never issue provider requests sequentially when they are independent.** Use
  `futures_util::future::join_all` / `join3`. A sequential fan-out is how the Home
  screen once blocked for minutes.
- Every outbound HTTP call must have a connect and total timeout.
- One failing provider must never fail the whole command. Collect errors into
  `providers_failed` and return partial results.
- No `unwrap()` on anything derived from the network, the database, or user input.
- Add migrations without dropping user data.

## Quality checklist
- [ ] No `unwrap()` on network/DB/user-derived values.
- [ ] Independent async work is joined, not awaited in a loop.
- [ ] The command has a typed TS wrapper and a dev fixture.
- [ ] Errors surface a message a user can act on.
- [ ] CI's Rust job is green.

## Common mistakes to avoid
- Awaiting in a `for` loop inside a command.
- Returning provider error strings verbatim to the UI.
- Adding a command but forgetting `lib.rs` registration (it compiles, then fails
  at runtime with "command not found").
