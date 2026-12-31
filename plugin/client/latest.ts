import type { QueryFunctionContext } from "@tanstack/react-query";
import type { Answer } from "../shared/answers.ts";

export interface Latest<Value> {
  value: Value | null;
  error: string | null;
}

export function keepingLast<Value>(read: () => Promise<Answer<Value>>) {
  return async ({ client, queryKey }: QueryFunctionContext): Promise<Latest<Value>> => {
    const answer = await read().catch((error: Error): Answer<Value> => ({ status: "failed", error: error.message }));
    if (answer.status === "read") return { value: answer.value, error: null };
    const before = client.getQueryData<Latest<Value>>(queryKey);
    return { value: before?.value ?? null, error: answer.error };
  };
}
