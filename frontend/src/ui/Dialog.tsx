import { X } from "lucide-react";
import { useId, useLayoutEffect, useRef, type ReactNode } from "react";

type Props = { title: string; onClose: () => void; children: ReactNode };

/** Render it only while it is open. The browser takes care of focus and the Escape key. */
export function Dialog({ title, onClose, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  // Not `useEffect`: closing has to happen before React removes the element. Otherwise the browser does
  // not move the focus back to the button that has opened the dialog.
  useLayoutEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => {
      dialog?.close();
    };
  }, []);

  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        // Keeps React in charge of what is open.
        event.preventDefault();
        onClose();
      }}
    >
      <header>
        <h2 id={titleId}>{title}</h2>
        <button type="button" className="icon-button" aria-label="Schliessen" onClick={onClose}>
          <X aria-hidden size={22} />
        </button>
      </header>
      {children}
    </dialog>
  );
}
