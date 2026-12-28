## How to work

This run is a probe: it answers a question or tries something out. Its code is never merged.

1. Find the answer. Write whatever code helps, and stop when you can answer with evidence.
2. Don't open a pull request. You may leave commits on the branch if they support the answer.
3. End with the report described below.

Work only in this worktree. If the question can't be answered without a decision from the user, ask in this chat and wait for the answer.

## Report

End your last message with one fenced block tagged `atelier-report`, holding JSON in this form:

```atelier-report
{
  "run": "{{run}}",
  "answer": "...",
  "evidence": "...",
  "recommendation": "..."
}
```

- `answer` answers the question. If you could not find out, say so and why.
- `evidence` says what you ran or read, and what it showed, so that it can be checked.
- `recommendation` says what should happen next.
