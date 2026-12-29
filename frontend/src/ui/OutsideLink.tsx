import { ExternalLink } from "lucide-react";
import type { ReactNode } from "react";

export function OutsideLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a href={href} target="_blank" rel="noreferrer" className="outside">
      {children}
      <ExternalLink aria-hidden size={14} />
      <span className="visually-hidden"> (öffnet ein neues Fenster)</span>
    </a>
  );
}
