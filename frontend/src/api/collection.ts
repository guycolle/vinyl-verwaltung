import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { releaseKey } from "./catalog";
import { request } from "./client";
import type { CollectionEntry } from "./generated/CollectionEntry";
import type { CollectionItem } from "./generated/CollectionItem";
import type { Created } from "./generated/Created";
import type { PurchaseInput } from "./generated/PurchaseInput";
import type { Statistics } from "./generated/Statistics";

const collectionKey = ["collection"] as const;

/** Everything that changes when a record is added, edited or removed. */
export function useInvalidateRecords() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all(
      [["collection"], ["wishlist"], ["statistics"], ["release"], ["search"]].map((queryKey) =>
        queryClient.invalidateQueries({ queryKey }),
      ),
    );
}

export function useCollection() {
  return useQuery({
    queryKey: [...collectionKey, "list"],
    queryFn: ({ signal }) => request<CollectionEntry[]>("GET", "/api/collection", { signal }),
  });
}

export function useCollectionItem(id: number) {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: [...collectionKey, "item", id],
    queryFn: async ({ signal }) => {
      const item = await request<CollectionItem>("GET", `/api/collection/${id}`, { signal });
      queryClient.setQueryData(releaseKey(item.release.id), item.release);
      return item;
    },
  });
}

export function useShops() {
  return useQuery({
    queryKey: [...collectionKey, "shops"],
    queryFn: ({ signal }) => request<string[]>("GET", "/api/collection/shops", { signal }),
  });
}

export function useAddToCollection(releaseId: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: (purchase: PurchaseInput) =>
      request<Created>("POST", "/api/collection", { body: { ...purchase, release_id: releaseId } }),
    onSuccess: invalidate,
  });
}

export function useUpdatePurchase(id: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: (purchase: PurchaseInput) =>
      request<undefined>("PUT", `/api/collection/${id}`, { body: purchase }),
    onSuccess: invalidate,
  });
}

export function useDeleteFromCollection(id: number) {
  const queryClient = useQueryClient();
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: () => request<undefined>("DELETE", `/api/collection/${id}`),
    onSuccess: async () => {
      queryClient.removeQueries({ queryKey: [...collectionKey, "item", id] });
      await invalidate();
    },
  });
}

export function useStatistics() {
  return useQuery({
    queryKey: ["statistics"],
    queryFn: ({ signal }) => request<Statistics>("GET", "/api/statistics", { signal }),
  });
}
