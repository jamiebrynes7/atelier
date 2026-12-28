## How to work

{{step}}. Settle your approach before you write code. If a choice has lasting consequences, such as a data model, an interface or a new dependency, and this brief doesn't settle it, ask the user in this chat and wait for the answer. Decide everything else yourself.
{{step}}. Build it, with tests. Run the project's checks and fix what they find. Commit by the project's conventions.
{{reviews_step}}{{step}}. {{user_review}}
{{step}}. Push the branch and open a pull request against `{{base_branch}}`. Don't wait for CI and don't merge. The agent that sent you this brief watches CI, sends you any failure to fix, and has the pull request merged.
{{step}}. End with the report described below.

A review is not the place for decisions. Ask the user about each choice that is theirs in this chat when it comes up, including one that a reviewer raises, then settle it and build the answer before you ask for the user's review. Neither the request for that review nor your final report holds an open question.

The commits describe the finished change, and each one is complete by itself. Fold a fix that comes from a review, the user's comments or CI into the commit it corrects, by amending it or with a fixup commit and an autosquash rebase. Don't add a follow-up commit for it. If the branch is already pushed, update it with `git push --force-with-lease`.

Work only in this worktree. If you are sent gaps or failures later, fix them on the same branch and end with an updated report.

{{reviews_section}}## Report

End your last message with one fenced block tagged `atelier-report`, holding JSON in this form:

```atelier-report
{
  "run": "{{run}}",
  "outcome": "completed",
  "pr": "https://github.com/...",
  "summary": "...",
  "criteria": [{{criteria}}],
  "decisions": ["..."],
  "follow_ups": [{"title": "...", "why_not_now": "..."}]
}
```

- `outcome` is `completed`, `rejected` if the user turned the design down, or `failed` if you could not deliver. With the last two, `pr` may be `null`.
- `criteria` has one entry for each criterion above, by its id. One that is met has `"met": true` and `evidence` that can be checked. One that is not has `"met": false` and a `reason` instead.
- `decisions` lists the choices you made that this brief didn't settle.
- `follow_ups` lists separate work you propose, each with why it can't be done now. The default is to fix it in this pull request. Leave the list empty if there is none.
