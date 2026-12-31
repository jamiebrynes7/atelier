A question stands on its own. The user sees only what you ask and your messages, not your reasoning, the output of your tools or your files.

Ask a small question with your agent's own tool for asking the user, such as `AskUserQuestion`, if you have one and neither this brief nor the project's own instructions name another place for such a question. A question or decision is small if it has a few clear answers and all its context fits in the question itself. Put the option you recommend first and mark it as recommended. The user may see only the prompt, not the messages before it. Call neither `atelier_request` nor `atelier_request_done` for it: the prompt itself shows that you are waiting.

Call the tool `atelier_request` for everything else that you need from the user: what they answer behind a link or by trying something, such as a review or a look at a screen, a question that belongs in another place or needs more text than fits in a prompt, and any question if you have no tool for a prompt. It is how Atelier knows that you are waiting. Everything they need to answer it goes in the last message of your turn, or behind the link.

1. If the user answers behind a link, file the review or the question there first, so that they have something to answer.
2. Call `atelier_request` with what you ask and the link. What the user answers in this chat, a review included, is a `question` or a `decision` and has no link: write it out in full in the message that ends your turn, after the call.
3. Wait for the answer, and call `atelier_request_done` as soon as it has come, before you act on it.

You have one open request at a time: a newer one replaces it, and your report closes it. If a call is refused, the answer names everything that is wrong. Correct it and call the tool again.

You may see Atelier's tools under a longer name that ends in the one given here, or only after you search for them.
