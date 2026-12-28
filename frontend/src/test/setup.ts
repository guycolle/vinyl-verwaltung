import "@testing-library/jest-dom/vitest";

// jsdom has no modal dialogs.
Object.assign(HTMLDialogElement.prototype, {
  showModal(this: HTMLDialogElement) {
    this.open = true;
  },
  close(this: HTMLDialogElement) {
    this.open = false;
  },
});

// Nor addresses for local files.
Object.assign(URL, { createObjectURL: () => "blob:test", revokeObjectURL: () => undefined });
