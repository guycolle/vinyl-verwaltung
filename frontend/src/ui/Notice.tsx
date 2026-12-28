import type { ReactNode } from "react";

type Props = { tone: "error" | "info"; children: ReactNode };

/** Screen readers announce errors right away and hints at the next pause. */
export function Notice({ tone, children }: Props) {
  return (
    <div className={`notice notice-${tone}`} role={tone === "error" ? "alert" : "status"}>
      {children}
    </div>
  );
}
