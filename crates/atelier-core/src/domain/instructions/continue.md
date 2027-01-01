1. Find the cause before you change anything. If the design itself turns out to be wrong, stop and ask the user, because a repair can't settle that.
2. Fix it with as small a change as possible, with a test where one can show it. Run the project's checks and fix what they find.
3. Have subagents review what you changed, as described under "Reviews by subagents". Skip this if no review could judge the change, such as a rebase without conflicts.
4. If the fix changes what the user sees, show it to them again and wait for their answer. What they approved before was the earlier version.
{% if review_level == "light" %}
5. The user has decided that this change needs no review of theirs, because it is mechanical and existing tests cover it. If the fix turned out not to be, ask the user to review it.
{% else %}
5. If the fix changes behaviour, ask the user to review it and wait for their answer. Their approval covers only the code that they saw. Address every comment, and ask again until the user approves.
{% endif %}
6. Amend the commit that the fix corrects, push with `git push --force-with-lease`, and end with the report described below. It judges all criteria of this brief again, not only those that the fix touches.

"Asking the user" below says where and how to ask, for a review as for a question.

The earlier run settled the design and built the change. Keep its decisions unless one of them is the cause. If this brief has a section "This kind of work", the whole change has to meet it, but don't repeat what the earlier run already did for it. If a choice with lasting consequences comes up, such as a data model, an interface or a new dependency, ask the user and wait for the answer. Neither a request for a review nor your report holds an open question.

The commits describe the finished change, and each one is complete by itself. Fold the fix into the commit it corrects, by amending it or with a fixup commit and an autosquash rebase. Don't add a follow-up commit for it. If the branch has no pull request yet, finish the change, push the branch and open one against `{{ base_branch }}`. Don't wait for CI and don't merge.

Work only in this worktree.

### Reviews by subagents

The fix gets two reviews, each by a fresh subagent of its own:

- One looks for bugs: wrong results, unhandled cases and errors, and missing tests.
- One looks at the design: unclear types and interfaces, logic in the wrong place, and needless complexity.

Commit your work first. The range to review is `git diff <the commit this run starts from> <your commit>`, with the commit that is named at the top of this brief. If you took in a newer base, that range holds the base's changes too: name the files or commits that are yours. If the earlier worker left the change unfinished, let them review the whole change instead, `git diff {{ base_commit }}...<your commit>`, or from the newer base if you took one in.

Give each subagent the goal, the criteria if there are any, what to look for, and the range. Keep your reasoning and the findings of the other review out of it. Tell it to report what it finds without changing any code, and to rate each finding as blocking, required or a suggestion. Fix each finding, or decline it with a reason, and run the project's checks again. If you fixed a blocking or required finding, have both review what changed since, at most three times in all.

A review is missing if you can't start a subagent for it, or if its subagent ends without a review. Never do it yourself instead. Finish with the other one, then end your turn with a message that says which review is missing and why, and wait for the answer. The agent that sent you this brief reads it, not the user, so call neither `atelier_report` nor `atelier_request` for it.

Say in your report what the reviews found, which one didn't run, and what you declined and why. Update the pull request's description if it is no longer right.
