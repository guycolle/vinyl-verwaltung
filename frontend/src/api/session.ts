import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, request, setCsrfToken } from "./client";
import type { Me } from "./generated/Me";

export const meKey = ["me"] as const;

/** The signed-in user, or `null` without a session. */
export function useMe() {
  return useQuery({
    queryKey: meKey,
    queryFn: async ({ signal }) => {
      try {
        const me = await request<Me>("GET", "/api/me", { signal });
        setCsrfToken(me.csrf_token);
        return me;
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) {
          return null;
        }
        throw error;
      }
    },
    staleTime: Infinity,
  });
}

export function useLogout() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => request<undefined>("POST", "/auth/logout"),
    onSuccess: () => {
      queryClient.setQueryData(meKey, null);
      // Nothing of the old user may stay in memory.
      queryClient.removeQueries({ predicate: (query) => query.queryKey[0] !== meKey[0] });
    },
  });
}

export function loginUrl(returnTo: string): string {
  return `/auth/login?return_to=${encodeURIComponent(returnTo)}`;
}
