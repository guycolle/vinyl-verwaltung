import { errorMessage } from "../api/messages";
import { Notice } from "./Notice";

export function Loading({ label }: { label: string }) {
  return (
    <div className="loading" role="status">
      <span className="turntable" aria-hidden />
      {label}
    </div>
  );
}

export function Failure({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  return (
    <div className="stack">
      <Notice tone="error">{errorMessage(error)}</Notice>
      {onRetry && (
        <button type="button" className="button" onClick={onRetry}>
          Noch einmal versuchen
        </button>
      )}
    </div>
  );
}
