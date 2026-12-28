import { useMutation, useQuery } from "@tanstack/react-query";

import { request } from "./client";
import { useInvalidateRecords } from "./collection";
import type { Created } from "./generated/Created";
import type { PurchaseInput } from "./generated/PurchaseInput";
import type { WishlistEntry } from "./generated/WishlistEntry";

export function useWishlist() {
  return useQuery({
    queryKey: ["wishlist"],
    queryFn: ({ signal }) => request<WishlistEntry[]>("GET", "/api/wishlist", { signal }),
  });
}

export function useAddToWishlist(releaseId: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: () => request<Created>("POST", "/api/wishlist", { body: { release_id: releaseId } }),
    onSuccess: invalidate,
  });
}

export function useUpdateWish(id: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: (notes: string) => request<undefined>("PUT", `/api/wishlist/${id}`, { body: { notes } }),
    onSuccess: invalidate,
  });
}

export function useDeleteWish(id: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: () => request<undefined>("DELETE", `/api/wishlist/${id}`),
    onSuccess: invalidate,
  });
}

/** Moves the entry into the collection. */
export function usePurchaseWish(id: number) {
  const invalidate = useInvalidateRecords();
  return useMutation({
    mutationFn: (purchase: PurchaseInput) =>
      request<Created>("POST", `/api/wishlist/${id}/purchase`, { body: purchase }),
    onSuccess: () => {
      // Without waiting: the wish disappears as soon as the new list arrives, and with it the component
      // that opens the record.
      void invalidate();
    },
  });
}
