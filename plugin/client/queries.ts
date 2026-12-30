import { queryOptions } from "@tanstack/react-query";
import { countDrafts, type Drafts, listStudios, type Studio } from "../shared/studios.ts";

const POLLING = { refetchInterval: 3_000, networkMode: "always", retry: false } as const;

export function studiosQuery(list: () => Promise<Studio[]>) {
  return queryOptions({ queryKey: [listStudios.name], queryFn: list, initialData: [] as Studio[], ...POLLING });
}

export function draftsQuery({ directory }: Studio, count: (input: { directory: string }) => Promise<Drafts>) {
  return queryOptions({
    queryKey: [countDrafts.name, directory],
    queryFn: () => count({ directory }).catch((error: Error): Drafts => ({ status: "failed", error: error.message })),
    ...POLLING,
  });
}
