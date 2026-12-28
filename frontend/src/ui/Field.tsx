import { useId, type ReactNode } from "react";

type Control = { id: string; "aria-describedby"?: string; "aria-invalid"?: true };

type Props = {
  label: string;
  hint?: string | undefined;
  error?: string | undefined;
  className?: string;
  children: (control: Control) => ReactNode;
};

/** Connects label, hint and error with an input for screen readers. */
export function Field({ label, hint, error, className = "", children }: Props) {
  const id = useId();
  const note = error ?? hint;
  const control: Control = { id };
  if (note) {
    control["aria-describedby"] = `${id}-note`;
  }
  if (error) {
    control["aria-invalid"] = true;
  }
  return (
    <div className={`field ${className}`}>
      <label htmlFor={id}>{label}</label>
      {children(control)}
      {note && (
        <p id={`${id}-note`} className={error ? "field-error" : "field-hint"}>
          {note}
        </p>
      )}
    </div>
  );
}
