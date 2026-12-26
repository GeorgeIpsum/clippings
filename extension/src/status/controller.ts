// The status bar item, the view's title, badge and message, and the
// configuration notices, all driven by `clippings/status` (spec 7.5, 7.7),
// and the progress of a full scan, driven by `clippings/scanProgress`.

import * as vscode from 'vscode';
import { NEEDS_SCAN_MESSAGE } from '../commands/scan';
import type { ScanProgressMode, ScanProgressParams, StatusParams } from '../protocol';
import type { Prompts } from '../ui/prompts';
import { OnceNotice, statusBarView, type StatusBarView } from './presentation';
import { progressMessage, progressSurfaces, VIEW_MESSAGE_GAP_MS } from './progress';
import { ProgressNotification } from './progressNotification';

/** The progress held and where it shows, for the tests. */
export interface ShownProgress {
  progress: ScanProgressParams | undefined;
  mode: ScanProgressMode;
  notification: boolean;
  viewMessage: string | undefined;
}

export class StatusController implements vscode.Disposable {
  private readonly item = vscode.window.createStatusBarItem('clippings.status', vscode.StatusBarAlignment.Left, 0);
  private readonly warnings = new OnceNotice();
  private readonly errors = new OnceNotice();
  /** What the item shows, for the tests: VS Code cannot report it. */
  shown: StatusBarView | undefined;
  private status: StatusParams | undefined;
  /** The latest progress of the running scan. */
  private latest: ScanProgressParams | undefined;
  /** The generation of the scan the view's message shows, if it shows one. */
  private scanInView: number | undefined;
  /** When the view's message was last set, as `performance.now()`. */
  private viewMessageAt = 0;
  /** Shows the progress that came too soon after the last message, when no later one does. */
  private viewTimer: NodeJS.Timeout | undefined;
  private readonly notification = new ProgressNotification(
    () => void vscode.commands.executeCommand('clippings.stopScan'),
  );

  constructor(
    private readonly view: vscode.TreeView<string>,
    private readonly prompts: Prompts,
    private mode: ScanProgressMode,
  ) {
    this.item.name = 'Clippings';
  }

  update(status: StatusParams): void {
    this.status = status;
    if (!status.scanning) this.latest = undefined;
    this.render();

    this.view.title = status.viewTitle;
    this.view.badge = status.badge.value > 0 ? { value: status.badge.value, tooltip: status.badge.tooltip } : undefined;

    const warning = this.warnings.next(status.warnings);
    if (warning) void this.prompts.message('warning', warning);
    const error = this.errors.next(status.error ? [status.error] : []);
    if (error) void this.showError(error);
  }

  /** Applies a changed `general.showScanningProgress` at once, from the status and progress held. */
  setMode(mode: ScanProgressMode): void {
    if (mode === this.mode) return;
    this.mode = mode;
    this.render();
  }

  /** Shows `p`, unless its scan has ended or a newer one has reported. */
  progress(p: ScanProgressParams): void {
    if (!this.status?.scanning) return;
    if (this.latest && p.generation < this.latest.generation) return;
    // Cancel dismisses the notification for one scan, not for the scan that replaces it.
    if (this.latest && p.generation > this.latest.generation && this.notification.dismissed) this.notification.close();
    this.latest = p;
    this.render();
  }

  /** The server stopped or was replaced: its scan is over, though no status says so. */
  clearProgress(): void {
    this.latest = undefined;
    if (this.status?.scanning) this.status = { ...this.status, scanning: false };
    this.render();
  }

  /** Presses the notification's Cancel, for the tests. */
  cancelNotification(): void {
    this.notification.cancel();
  }

  get shownProgress(): ShownProgress {
    return {
      progress: this.latest,
      mode: this.mode,
      notification: this.notification.open,
      viewMessage: this.view.message,
    };
  }

  /** Draws everything a running scan changes: the status bar item, the view's message and the notification. */
  private render(): void {
    const { status, latest, mode } = this;
    if (!status) return;
    const bar = statusBarView(status, latest, mode);
    this.item.text = bar.text;
    this.item.tooltip = bar.tooltip;
    this.item.command = bar.command;
    if (bar.visible) this.item.show();
    else this.item.hide();
    this.shown = bar;

    const surfaces = progressSurfaces(mode);
    const progress = status.scanning ? latest : undefined;
    this.renderViewMessage(status, surfaces.tree ? progress : undefined);

    if (progress && surfaces.notification) this.notification.report(progressMessage(progress), progress.elapsedMs);
    else this.notification.close();
  }

  /** Sets the view's message, no more often than VS Code can take it (`VIEW_MESSAGE_GAP_MS`). */
  private renderViewMessage(status: StatusParams, progress: ScanProgressParams | undefined): void {
    if (progress && progress.generation === this.scanInView) {
      const wait = this.viewMessageAt + VIEW_MESSAGE_GAP_MS - performance.now();
      if (wait > 0) {
        // The server is silent while the walk is stuck on one file, so no later message may come.
        this.viewTimer ??= setTimeout(() => {
          this.viewTimer = undefined;
          this.render();
        }, wait);
        return;
      }
    }
    this.clearViewTimer();
    this.scanInView = progress?.generation;
    const idle = status.needsScan && !status.scanning ? NEEDS_SCAN_MESSAGE : undefined;
    const message = progress ? `Scanning... ${progressMessage(progress)}` : idle;
    // Setting even the same message restarts VS Code's debounce.
    if (message === this.view.message) return;
    this.view.message = message;
    this.viewMessageAt = performance.now();
  }

  private clearViewTimer(): void {
    clearTimeout(this.viewTimer);
    this.viewTimer = undefined;
  }

  private async showError(message: string): Promise<void> {
    const choice = await this.prompts.message('warning', message, 'Open Settings');
    if (choice === 'Open Settings') await vscode.commands.executeCommand('workbench.action.openSettings', 'clippings');
  }

  dispose(): void {
    this.clearViewTimer();
    this.notification.close();
    this.item.dispose();
  }
}
