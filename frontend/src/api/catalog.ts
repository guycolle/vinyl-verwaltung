import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";

import { request } from "./client";
import type { AlbumList } from "./generated/AlbumList";
import type { PressingList } from "./generated/PressingList";
import type { ReleaseView } from "./generated/ReleaseView";
import type { Source } from "./generated/Source";

const minutes = 60_000;

export const releaseKey = (id: number) => ["release", id] as const;

/** Everything can be empty. The genre is the name at Discogs. */
export type TextSearch = {
  artist: string;
  title: string;
  catalogNumber: string;
  genre: string;
  year: string;
};

export function useBarcodeSearch(barcode: string) {
  return useQuery({
    queryKey: ["search", "barcode", barcode],
    queryFn: ({ signal }) =>
      request<PressingList>("GET", `/api/search/barcode?${new URLSearchParams({ barcode })}`, { signal }),
    enabled: barcode !== "",
    staleTime: 5 * minutes,
  });
}

export function useTextSearch(search: TextSearch) {
  return useInfiniteQuery({
    queryKey: ["search", "text", search],
    queryFn: ({ signal, pageParam }) => {
      const all = {
        artist: search.artist,
        title: search.title,
        catalog_number: search.catalogNumber,
        genre: search.genre,
        year: search.year,
        page: String(pageParam),
      };
      const parameters = new URLSearchParams(Object.entries(all).filter(([, value]) => value !== ""));
      return request<AlbumList>("GET", `/api/search/text?${parameters}`, { signal });
    },
    initialPageParam: 1,
    getNextPageParam: (page) => page.next_page,
    enabled: Object.values(search).some((value) => value !== ""),
    staleTime: 5 * minutes,
  });
}

export function usePressings(masterId: number, catalogNumber: string) {
  const parameters = new URLSearchParams({ catalog_number: catalogNumber });
  return useQuery({
    queryKey: ["search", "pressings", masterId, catalogNumber],
    queryFn: ({ signal }) =>
      request<PressingList>("GET", `/api/masters/${masterId}/pressings?${parameters}`, { signal }),
    staleTime: 5 * minutes,
  });
}

/** Takes a release over into our catalog. Repeating it is harmless. */
export function useImport(source: Source, id: string) {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: ["import", source, id],
    queryFn: async ({ signal }) => {
      const release = await request<ReleaseView>("POST", "/api/releases/import", {
        body: { source, id },
        signal,
      });
      queryClient.setQueryData(releaseKey(release.id), release);
      return release;
    },
    gcTime: 0,
  });
}

export function useRelease(id: number) {
  return useQuery({
    queryKey: releaseKey(id),
    queryFn: ({ signal }) => request<ReleaseView>("GET", `/api/releases/${id}`, { signal }),
  });
}

/** Lets the backend look for a description if there is none yet. */
export function useDescription(release: ReleaseView) {
  return useQuery({
    queryKey: ["description", release.id],
    queryFn: async ({ signal }) => {
      const updated = await request<ReleaseView>("POST", `/api/releases/${release.id}/description`, { signal });
      return updated.description;
    },
    enabled: release.description === null && release.source !== null,
    staleTime: Infinity,
    retry: false,
  });
}
