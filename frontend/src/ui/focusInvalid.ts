import { flushSync } from "react-dom";

/** Shows the errors of a form and moves to the first one, which can be outside of the screen. */
export function showErrors(form: HTMLFormElement, show: () => void) {
  flushSync(show);
  form.querySelector<HTMLElement>("[aria-invalid]")?.focus();
}
