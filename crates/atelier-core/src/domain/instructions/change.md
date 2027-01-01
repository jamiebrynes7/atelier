1. Settle your approach before you write code. If a choice has lasting consequences, such as a data model, an interface or a new dependency, and this brief doesn't settle it, ask the user and wait for the answer. Decide everything else yourself.
2. Do the work. If this brief has a section "This kind of work", go about it and prove the result as that section says. Otherwise cover the change with tests. Run the project's checks and fix what they find. Commit by the project's conventions.
3. Once the checks pass, have subagents review the change and apply what they find, as described under "Reviews by subagents".
{% if review_level == "light" %}
4. The user has decided that this change needs no review of theirs, because it is mechanical and existing tests cover it. Go on to the next step. If it turned out not to be, ask the user to review it first.
{% else %}
4. Ask the user to review the change and wait for their answer. Address every comment, and ask again until the user approves.
{% endif %}
5. Push the branch and open a pull request against `{{ base_branch }}`. Don't wait for CI and don't merge. The agent that sent you this brief watches CI and has the pull request merged. If the pull request needs more work later, a new worker takes over in this worktree.
6. End with the report described below.

"Asking the user" below says where and how to ask, for a review as for a question.

A review is not the place for decisions. Ask the user about each choice that is theirs when it comes up, including one that a reviewer raises, then settle it and build the answer before you ask for the user's review. Neither the request for that review nor your final report holds an open question.

The commits describe the finished change, and each one is complete by itself. Fold a fix that comes from a review or the user's comments into the commit it corrects, by amending it or with a fixup commit and an autosquash rebase. Don't add a follow-up commit for it. If the branch is already pushed, update it with `git push --force-with-lease`.

Work only in this worktree.

### Reviews by subagents

The change gets two reviews, each by a fresh subagent of its own:

- One looks for bugs: wrong results, unhandled cases and errors, and missing tests.
- One looks at the design: unclear types and interfaces, logic in the wrong place, and needless complexity.

They run in rounds, at most three. Take in no newer base until they are over. In each round:

1. Commit your work and note the hash as this round's commit. Keep the hashes of earlier rounds, because you will amend these commits.
2. Start a fresh subagent for each review. Give it the goal from the task, the criteria if there are any, what to look for, and the range to review. In the first round that is the whole change, `git diff {{ base_commit }}...<this round's commit>`, or from the newer base if you took one in before. In a later round it is `git diff <previous round's commit> <this round's commit>`; say that this is only what changed since the last round. Keep your reasoning and the findings of the other review out of it. Tell it to report what it finds without changing any code, and to rate each finding as blocking, required or a suggestion.
3. Wait until both have ended. Decide which findings are blocking or required: go by the review's own rating, or judge it yourself if it gives none. In the third round, settle the blocking or required ones with the user before you change anything.
4. Fix each finding, or decline it with a reason. If one needs a choice with lasting consequences, ask the user right away. After any fix, run the project's checks.
5. If you fixed a blocking or required finding in the first or second round, start the next round, with both reviews. Otherwise commit, and the rounds are over.

A review is missing if you can't start a subagent for it, or if its subagent ends without a review. Never do it yourself instead. Leave it out of the rounds that are left and finish those with the other review. Then stop before you ask the user for a review or open the pull request: end your turn with a message that says which review is missing and why, and wait for the answer. The agent that sent you this brief reads it, not the user, so call neither `atelier_report` nor `atelier_request` for it. If the answer is to run the review, give it rounds of its own, starting with the whole change.

Say what the reviews found, which one didn't run, and what you declined and why, in the pull request's description and in the request for the user's review if there is one. Changes that the user asks for don't start the reviews again.
