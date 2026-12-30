import { queryOptions } from "@tanstack/react-query";
import { type Answer, listStudios, readOverview, type Studio } from "../shared/studios.ts";

const POLLING = { refetchInterval: 3_000, networkMode: "always", retry: false } as const;

export function studiosQuery(list: () => Promise<Studio[]>) {
  return queryOptions({ queryKey: [listStudios.name], queryFn: list, initialData: [] as Studio[], ...POLLING });
}

export function overviewQuery({ directory }: Studio, read: (input: { directory: string }) => Promise<Answer>) {
  return queryOptions({
    queryKey: [readOverview.name, directory],
    queryFn: () => read({ directory }).catch((error: Error): Answer => ({ status: "failed", error: error.message })),
    ...POLLING,
  });
}
