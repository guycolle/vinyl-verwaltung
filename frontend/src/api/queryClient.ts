import { MutationCache, QueryCache, QueryClient } from "@tanstack/react-query";

import { ApiError } from "./client";
import { meKey } from "./session";

export function createQueryClient(): QueryClient {
  const onError = (error: Error) => {
    // The session has ended: show the login page.
    if (error instanceof ApiError && error.status === 401) {
      client.setQueryData(meKey, null);
    }
  };
  const client = new QueryClient({
    queryCache: new QueryCache({ onError }),
    mutationCache: new MutationCache({ onError }),
    defaultOptions: {
      // The default waits silently for a connection. An error message is more helpful, and a record
      // must not be saved later without anybody noticing.
      mutations: { networkMode: "always" },
      queries: {
        networkMode: "always",
        staleTime: 30_000,
        // Only connection problems are worth another try. The backend retries upstream errors.
        retry: (count, error) => count < 2 && error instanceof ApiError && error.status === 0,
      },
    },
  });
  return client;
}
