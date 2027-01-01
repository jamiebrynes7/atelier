# Atelier

Atelier is a command-line tool and a [Paseo](https://paseo.sh) plugin for directing coding agents across
several GitHub repositories. Tickets, specs and the history of the work live in a private git repository
of your own, the **studio**. An agent that you talk to there, a **thread**, plans the work and starts
other agents, the **workers**, which each work on one ticket in a worktree of its repository and open a
pull request.

This is a personal tool at an early stage, built around its author's own workflow. It can change or break
at any time, and there is no promise of support.

## Install

You need macOS on Apple silicon or Linux on x86-64, [Nix](https://nixos.org) with flakes, Paseo 0.23.0 or
later with plugins turned on (`paseo daemon config set pluginsEnabled true`), a coding agent that Paseo can
run, such as Claude Code, and [`gh`](https://cli.github.com), logged in.

```bash
nix profile add github:jamiebrynes7/atelier
nix build github:jamiebrynes7/atelier#plugin --out-link ~/.local/state/atelier/plugin
paseo plugin install ~/.local/state/atelier/plugin
```

## Example

You create a studio, say where your checkouts are and which agent the workers use, and register a repository.
Its checkout has to be at `<checkout_root>/github.com/<owner>/<name>`. Then you add a ticket, and approve
it once it is clear what should be built.

```bash
atelier studio init ~/studio && cd ~/studio
mkdir -p hosts/local
echo 'checkout_root = "~/code"' > hosts/local/config.toml
printf '[worker]\nprovider = "claude"\n' > atelier.toml
atelier commit hosts/local/config.toml atelier.toml
atelier repository add ~/code/github.com/you/site
atelier ticket add "Show stale pull requests" --kind feature --repo site
atelier ticket ready <ticket>
```

Then you add the studio's folder to Paseo as a project, start an agent there and ask it to deliver the
ticket with `atelier`. That agent is the thread, and it runs the rest:

```bash
atelier ticket claim <ticket>
atelier run start <ticket> --repo site --context task.md
atelier wait
atelier ticket accept <ticket> --checked <commit>
atelier ticket merge <ticket> --approved
atelier ticket close <ticket>
```

`task.md` is the thread's description of the task. The worker builds it, asks you to review it, opens the
pull request and reports. `atelier wait` returns at each such event, so the thread runs it again until the
pull request is ready. Then it checks the result, merges it once you agree, and closes the ticket if no more
work follows.

[docs/usage.md](docs/usage.md) covers settings and upkeep, and the
[design spec](docs/specs/2026-12-27-atelier-design.md) the ideas behind it, some of which aren't built yet.

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
