import type { PluginAgentCommandContext, PluginClientContext } from "@getpaseo/plugin/client";
import { captureOutcome, COMMAND, startCapture } from "../../shared/capture.ts";
import { IdeaPill, labelOf, type Progress } from "./pill.ts";

type Button = Pick<Parameters<PluginClientContext["addComposerPill"]>[0]["button"], "icon" | "behavior">;

export interface Looks {
  icon(status: Progress["status"]): Button["icon"];
  popover(pill: IdeaPill): Button["behavior"];
}

export function offerCapture(client: PluginClientContext, looks: Looks) {
  const pills = new Set<IdeaPill>();
  let count = 0;

  function show({ agent, workspace }: PluginAgentCommandContext, text: string): IdeaPill {
    return new IdeaPill(text, (pill) => {
      pills.add(pill);
      const look = (progress: Progress) => ({ title: labelOf(progress), icon: looks.icon(progress.status) });
      const registration = client.addComposerPill({
        id: `idea-${++count}`,
        workspaceId: workspace.id,
        agentId: agent.id,
        button: { ...look({ status: "writing" }), behavior: looks.popover(pill) },
      });
      return {
        update: (progress) => registration.update(look(progress)),
        remove() {
          pills.delete(pill);
          registration.remove();
        },
      };
    });
  }

  async function capture(pill: IdeaPill) {
    const lost = (cause: unknown) => {
      const reason = cause instanceof Error ? cause.message : "The plugin gave no answer";
      pill.settle({ status: "not filed", reason, mayBeFiled: true });
    };
    try {
      const { id } = await client.rpc(startCapture, { text: pill.text });
      const onClosed = ({ error }: { error?: Error }) => lost(error);
      await client.subscribe(captureOutcome, { id }, (outcome) => pill.settle(outcome), { onClosed }).ready;
    } catch (cause) {
      lost(cause);
    }
  }

  const withdraw = client.addSlashCommand({
    name: COMMAND,
    description: "File an idea as a draft ticket, without this chat's agent seeing it",
    argumentHint: "<idea>",
    context: "agent",
    onSubmit({ args, ...chat }) {
      if (args.trim() === "") throw new Error(`Type the idea after the command: /${COMMAND} <idea>`);
      void capture(show(chat, args));
    },
  });

  return () => {
    for (const pill of pills) pill.dismiss();
    return withdraw();
  };
}
