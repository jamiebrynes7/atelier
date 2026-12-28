## Reviews by subagents

The reviews of this change, each named by the skill it uses:

{{skills}}

They run in rounds, at most three. Take in no newer base until they are over. In each round:

1. Commit your work and note the hash as this round's commit. Keep the hashes of earlier rounds, because you will amend these commits.
2. Start a fresh subagent for each review. Give it the goal from the task, the criteria if there are any, and the range to review. In the first round that is the whole change, `git diff {{base_commit}}...<this round's commit>`, or from the newer base if you took one in before. In a later round it is `git diff <previous round's commit> <this round's commit>`; say that this is only what changed since the last round. Keep your reasoning and the findings of other reviews out of it. Tell it to use the skill, to report what it finds without changing any code, and to stop and say so if it can't use the skill.
3. Wait until all have ended. Decide which findings are blocking or required: go by the review's own rating, or judge it yourself if it gives none. In the third round, settle the blocking or required ones with the user in this chat before you change anything.
4. Fix each finding, or decline it with a reason. If one needs a choice with lasting consequences, ask the user in this chat right away. After any fix, run the project's checks.
5. If you fixed a blocking or required finding in the first or second round, start the next round, with every review. Otherwise commit, and the rounds are over.

A review is missing if its skill isn't available, if you can't start a subagent for it, or if its subagent ends without a review. Never do it yourself instead. Leave it out of the rounds that are left and finish those with the other reviews. Then stop before the next step of "How to work": end your turn with a message that says which review is missing and why, and wait for the answer. The agent that sent you this brief reads it, not the user, so call neither `atelier_report` nor `atelier_request` for it. If the answer is to run the review, give it rounds of its own, starting with the whole change.

Say what the reviews found, which one didn't run, and what you declined and why, in the pull request's description and in the request for the user's review if there is one. Changes that the user asks for and fixes for CI don't start the reviews again.

