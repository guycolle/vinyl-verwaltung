import { ArrowLeft } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router";

type Props = {
  title: string;
  /** Where the arrow leads when there is no earlier page in the history of the app. */
  parent?: string;
  /** For pages with a heading of their own further down. */
  hideTitle?: boolean;
  children?: ReactNode;
};

export function PageHeader({ title, parent, hideTitle = false, children }: Props) {
  const navigate = useNavigate();
  const { key } = useLocation();
  useEffect(() => {
    document.title = `${title} · Vinyl-Verwaltung`;
  }, [title]);

  return (
    <header className="page-header">
      {parent && (
        <button
          type="button"
          className="icon-button"
          aria-label="Zurück"
          onClick={() => {
            // `default` is the key of the first page after opening the app.
            void (key === "default" ? navigate(parent) : navigate(-1));
          }}
        >
          <ArrowLeft aria-hidden size={22} />
        </button>
      )}
      {!hideTitle && <h1>{title}</h1>}
      {children}
    </header>
  );
}
