# Code style

How Rust in this repo is organized and written. Tools check what they can. The rest is here,
and code review holds new code to it.

## What the tools enforce

| Rule | Tool | Says |
|---|---|---|
| `no-comments-*` | ast-grep | No comments in `.rs`, `.ts`, `.tsx`, `.nix`, `.yml`. Reasoning goes in names, types, tests and the commit message. |
| `no-reexport` | ast-grep | No `pub use` / `pub(crate) use`. Use an item at the path of the module that defines it. |
| `underscore-name-one-word` | ast-grep | An `_`-prefixed binding, parameter or field is one word: `_guard`, not `_held_until_the_commit`. |
| `no-sibling-test-module` | ast-grep | No `mod foo_tests;`. Tests live in the module they test. |
| `allow_attributes`, `allow_attributes_without_reason` | clippy | Suppress a lint with `#[expect(lint, reason = "...")]`, never `#[allow]`. |
| `self_named_module_files` | clippy | A module with children is `foo/mod.rs`, not `foo.rs` beside `foo/`. |

## Core and front ends

`atelier-core` is written so that a daemon or an app could use it in place of the CLI.

- **Core holds the behaviour**: the data format, the invariants, commits, and access to Paseo and
  GitHub.
- **Core knows nothing of its caller.** It takes typed values and returns typed results and errors.
  It doesn't parse arguments, print, exit, or read the current directory or environment; the front
  end passes those in.
- **`atelier-cli` only translates**: arguments into core calls, and results into text, JSON and exit
  codes. If a second front end would need the same logic, it belongs in core.

## Types own their behaviour

- **Constructors live on the type**, not in free functions or repeated struct literals.
- **Use `From` / `TryFrom` for plain conversions**, and `X::of(&y)` for derived views that compute
  something.
- **A free function whose first argument is a type is usually a method on that type.**
- **Use the type that exists.** Give an id or key its own type. Prefer an enum to a `bool` parameter
  or return value whose meaning needs explaining.
- **Inline one-call wrappers** that only rename or forward a call.
- **Put a type's `impl` blocks directly under it**, before the next type. The file's main type comes
  first, and its supporting types follow.

## The domain layer

`atelier-core/src/domain` says what tickets, workstreams and their parts are. It knows nothing of
how or where they are stored.

- **`storage` owns files:** formats, folder names, the archive, locking and commits. It depends on
  `domain`, and every write to a studio's files goes through a `Change`.
- **`studio` owns rules:** what may be closed, moved or approved, and which event a change records.
  It names a ticket's home, never a path.
- **`beans` reads another tracker's files.** What becomes of them is a rule, so it is in `studio`.
- **`checkout` owns the projects' local checkouts:** where they belong, reading their remotes and
  fast-forwarding them.
- **Serde derives stay on domain types**, so that fields are listed once. The layout of the file
  around them belongs to `storage`.

- **One file per concept, side by side:** `criteria.rs` is next to `ticket.rs`, not inside it.
- **Names don't repeat their module:** `ticket::Id`, not `TicketId`. Outside the module, import the
  module and write `ticket::Id`, so that the context shows where the type is used. A type whose name
  says enough by itself, such as `Title` or `Ticket`, may be imported directly.

## Modules and visibility

- **Group by concept.** When a directory passes about a dozen sibling modules, or several files
  share a prefix, nest them.
- **No file for one item with one caller.** It belongs with the code that uses it.
- **No god files.** When one type does several jobs, give each job its own module.
- **No facades.** Make a module `pub` if other crates use it, and `pub(crate)` if only this crate
  does.
- **Fields are private, with methods**, unless the type is plain data.

## Names do not stand in for comments

The no-comments rule is not met by moving the comment into a name. If a name needs a sentence,
change the type or the shape of the code instead. Test names may be long; test helpers, constants
and production identifiers may not.

## Errors

- **Error types are enums, not `String`.** Wrap a typed source with `#[from]`; don't flatten it with
  `.to_string()`.
- **Convert one error to another in one place**, not at each call site.

## Tests

- Test domain behaviour in `atelier-core`. Test the command-line contract by running the real binary.
- Unit tests go in the module's own `#[cfg(test)] mod tests`, inline or as `foo/tests.rs`.
- A crate's integration tests are one test binary, `tests/<name>/main.rs`, with a `support.rs`
  module for shared helpers.
- Test constants derive from production constants, and helpers call production code instead of
  reimplementing it.
