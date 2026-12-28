import type { TrackInput } from "../../api/generated/TrackInput";

// `A1 Intro`, `A. Intro` or `1. Intro`, but not `99 Luftballons` or `A Day in the Life`.
const line = /^(?:(?:([A-Z]{1,2}\d{1,2})[.)]?|([A-Z]{1,2}|\d{1,2})[.)])\s+)?(.*?)(?:\s+(\d{1,3}:\d{2}))?$/;

/** One track per line: `A1 Intro 1:02`. Position and duration are optional. */
export function parseTracks(text: string): TrackInput[] {
  return text
    .split("\n")
    .map((entry) => entry.trim())
    .filter((entry) => entry !== "")
    .map((entry) => {
      const match = line.exec(entry);
      return {
        position: match?.[1] ?? match?.[2] ?? null,
        title: match?.[3] ?? entry,
        duration: match?.[4] ?? null,
      };
    });
}
