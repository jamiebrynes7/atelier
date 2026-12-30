import { z } from "zod";
import { checkedTool, text } from "./checked-tool.ts";

const ANSWERED_ELSEWHERE = ["review", "ui_check"];
const ANSWERED_IN_CHAT = ["decision", "question"];

export const request = checkedTool({
  name: "atelier_request",
  title: "Ask the user",
  description: `Tell Atelier that you are waiting for the user. Call it each time you need something from them, after you filed or wrote what it is about and before you wait.

- kind (required): "review" for a review of your work, "ui_check" for a look at a screen, "decision" for a choice that is the user's, "question" for anything else.
- ask (required): what you ask, 1 to 80 characters on one line, because it becomes a row in a list.
- link: the address where the user answers, such as obelus://session/ob-4k2m9x or an https address. Leave it out only for a decision or a question that is answered in your chat. A review in your chat is a question.

You have one open request at a time. A newer one replaces it, and atelier_request_done or your report closes it.`,
  fields: {
    kind: z.enum([...ANSWERED_ELSEWHERE, ...ANSWERED_IN_CHAT]),
    ask: text.max(80).regex(/^[^\r\n]*$/, "must be a single line"),
    link: z.url("must be an address, or left out for a question or a decision that is answered in your chat").optional(),
  },
  problemsAcrossFields: ({ kind, link }) =>
    ANSWERED_ELSEWHERE.some((elsewhere) => elsewhere === kind) && link === undefined
      ? [`link: a ${kind} needs the address where the user answers`]
      : [],
  notesWhenAccepted: ({ ask }, requested_at) => ({ request: { ask: String(ask).trim(), requested_at } }),
});

export const requestDone = checkedTool({
  name: "atelier_request_done",
  title: "The user has answered",
  description: "Tell Atelier that the user's answer to your open request has come. Call it as soon as you have the answer, before you act on it. It takes no input.",
  fields: {},
  notesWhenAccepted: () => ({ request: null }),
});
