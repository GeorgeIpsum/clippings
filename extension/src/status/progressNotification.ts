// The notification of a running full scan: one `withProgress` toast, open
// from 500 ms into the scan until it ends or the user cancels it.

import * as vscode from 'vscode';
import { NOTIFICATION_DELAY_MS } from './progress';

/** One open toast. VS Code may run its callback after the toast was asked for, or even after it closed. */
interface Toast {
  message: string;
  reporter?: vscode.Progress<{ message?: string }>;
  resolve: () => void;
}

export class ProgressNotification {
  private toast: Toast | undefined;
  private cancelled = false;

  constructor(private readonly onCancel: () => void) {}

  get open(): boolean {
    return this.toast !== undefined;
  }

  /** The user cancelled during this scan. Stays set until `close()`. */
  get dismissed(): boolean {
    return this.cancelled;
  }

  /**
   * Opens the toast once the scan has run for `NOTIFICATION_DELAY_MS`, then
   * keeps it and updates its message. Does nothing while dismissed.
   */
  report(message: string, elapsedMs: number): void {
    if (this.cancelled) return;
    if (this.toast) {
      this.toast.message = message;
      this.toast.reporter?.report({ message });
    } else if (elapsedMs >= NOTIFICATION_DELAY_MS) {
      this.show(message);
    }
  }

  /** What the toast's Cancel button runs. */
  cancel(): void {
    this.cancelled = true;
    this.finish();
    this.onCancel();
  }

  /** Closes the toast and lets the next scan open one again. */
  close(): void {
    this.cancelled = false;
    this.finish();
  }

  private finish(): void {
    this.toast?.resolve();
    this.toast = undefined;
  }

  private show(message: string): void {
    let resolve = () => {};
    const done = new Promise<void>((r) => (resolve = r));
    const toast: Toast = { message, resolve };
    this.toast = toast;
    void vscode.window.withProgress(
      { location: vscode.ProgressLocation.Notification, title: 'Clippings: Scanning', cancellable: true },
      (reporter, token) => {
        toast.reporter = reporter;
        reporter.report({ message: toast.message });
        token.onCancellationRequested(() => {
          // A late Cancel on a toast that is already closed must not stop the next scan.
          if (this.toast === toast) this.cancel();
        });
        return done;
      },
    );
  }
}
