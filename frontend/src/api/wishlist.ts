import { useMutation, useQuery } from "@tanstack/react-query";

import { request } from "./client";
import { useInvalidateRecords } from "./collection";
import type { Created } from "./generated/Created";
import type { OffersView } from "./generated/OffersView";
import type { PurchaseInput } from "./generated/PurchaseInput";
import type { ShopList } from "./generated/ShopList";
import type { WishlistEntry } from "./generated/WishlistEntry";

export function useWishlist() {
  return useQuery({
    queryKey: ["wishlist"],
    queryFn: ({ signal }) => request<WishlistEntry[]>("GET", "/api/wishlist", { signal }),
  });
}

const hour = 3_600_000;

/** Copies for sale at Discogs. `null` if Discogs does not know the record. */
export function useOffers(id: number) {
  return useQuery({
    queryKey: ["offers", id],
    queryFn: ({ signal }) => request<OffersView | null>("GET", `/api/wishlist/${id}/offers`, { signal }),
    staleTime: hour,
  });
}

/** Searches the web. Every request has a price, so the result is kept and nothing is repeated on its own. */
export function useShops(id: number) {
  return useQuery({
    queryKey: ["shops", id],
    queryFn: () => request<ShopList>("POST", `/api/wishlist/${id}/shops`),
    staleTime: Infinity,
    gcTime: hour,
    retry: false,
    refetchOnReconnect: false,
    refetchOnWindowFocus: false,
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
