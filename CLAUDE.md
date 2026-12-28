# Atelier

Freshness: 2026-12-28

Orchestrates coding agents across many repositories, on top of Paseo. Design and vocabulary:
`docs/specs/2026-12-27-atelier-design.md`.

## Tickets

Atelier tracks its own work, in the studio at `~/workspace/github.com/jamiebrynes7/studio`. There are
no beans here. Run the CLI from this checkout, for example to list the open tickets:

```bash
export ATELIER_STUDIO=~/workspace/github.com/jamiebrynes7/studio
direnv exec . cargo run -q -p atelier-cli -- ticket list
```

Only the user decides that a ticket is `ready`.

## Commands

The toolchain comes from the flake's devShell (`.envrc` loads it). In a non-interactive shell,
prefix commands with `direnv exec .`, or `cargo` is not on `PATH`. A fresh worktree needs
`direnv allow .` once. Run this before committing:

```bash
direnv exec . bash -c "cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo nextest run --workspace && ast-grep scan --no-ignore hidden"
```

CI runs `nix flake check`, which adds the release build, `nixfmt` and the ast-grep rule tests. Pull
requests check `x86_64-linux` only; master also checks `aarch64-darwin`, and is the only branch that
pushes to the nimbus cache.

Nix sees only files git knows about, so `git add` a new file before a `nix` command.

## Layout

- `crates/atelier-core`: the domain logic, independent of any front end.
- `crates/atelier-cli`: a thin front end that builds the `atelier` binary.
- `nix/project.nix`: the package, checks and devShell, for each system in `flake.nix`.

Shared dependencies go in the root `[workspace.dependencies]`.

## Conventions

- **Code style:** follow `docs/code-style.md`, above all the boundary between core and front ends.
- **No comments** in Rust (doc comments included), Nix or YAML; ast-grep enforces it. Put the
  reasoning in names, types, tests and the commit message.
- **Commit subjects** are `<area>: <imperative summary>`, without Conventional Commits prefixes.
  Areas are `core:`, `cli:`, `flake.nix:`, `ci:` and `docs:`.
- **Commits for a ticket** end with a `Ticket: <id>` trailer.
