// Filled in by vite.config.ts.
declare const __VERSION__: string;
declare const __REVISION__: string;

export const version = __VERSION__;

/** Tells builds apart even if they have the same version. Empty outside of the image. */
export const revision = __REVISION__;
