import { useState } from "react";

type Props = {
  url: string | null;
  /** Shown on the label of the drawn record when there is no picture. */
  title: string;
  /** Leave out when the title stands next to the cover. */
  alt?: string;
  eager?: boolean;
};

export function Cover({ url, title, alt = "", eager = false }: Props) {
  // Remembers the address, so a new one gets a new chance.
  const [failedUrl, setFailedUrl] = useState<string | null>(null);
  if (url && url !== failedUrl) {
    return (
      <img
        className="cover"
        src={url}
        alt={alt}
        loading={eager ? "eager" : "lazy"}
        decoding="async"
        referrerPolicy="no-referrer"
        onError={() => {
          setFailedUrl(url);
        }}
      />
    );
  }
  return (
    <div className="cover cover-missing" {...(alt ? { role: "img", "aria-label": alt } : { "aria-hidden": true })}>
      <span>{title.trim().charAt(0).toUpperCase() || "?"}</span>
    </div>
  );
}
