// The scan diagnostics snapshot: the server's answer, or why there is none,
// with the facts only the extension knows. Pure.

import {
  buttons,
  scanProgressMode,
  statusBarClickBehaviour,
  type Buttons,
  type ClickBehaviour,
} from '../config/clientSettings';
import type { ScanDiagnosticsResult, ScanProgressMode, Settings } from '../protocol';
import type { CandidateSource } from '../server/candidates';

/** How long the export waits for the server before it opens without its part. */
export const SCAN_DIAGNOSTICS_TIMEOUT_MS = 2000;

export interface ServerProcessInfo {
  running: boolean;
  pid: number | null;
  /** The binary the last start resolved to; null when none was found. */
  binary: { source: CandidateSource; path: string; version: string; target: string } | null;
  recentCrashes: number;
  /** Why the last start failed; null once a server runs. */
  lastStartError: string | null;
}

/** The settings the server does not see. */
export interface ClientFacts {
  showScanningProgress: ScanProgressMode;
  statusBarClickBehaviour: ClickBehaviour;
  buttons: Buttons;
  /** How many scopes are defined. */
  scopes: number;
  serverPathSet: boolean;
  serverLogLevel: string;
  traceServer: string;
}

export interface ExtensionFacts {
  version: string;
  protocolVersion: number;
  vscodeVersion: string;
  platform: string;
  arch: string;
  remoteName: string | null;
  workspaceTrusted: boolean;
  workspaceFolders: number;
  clientSettings: ClientFacts;
}

export interface Snapshot {
  schemaVersion: 1;
  /** UTC, whole seconds. */
  generatedAt: string;
  extension: ExtensionFacts;
  serverProcess: ServerProcessInfo;
  server: ScanDiagnosticsResult | null;
  /** Why `server` is null. */
  serverUnavailable: string | null;
}

export function clientFacts(
  settings: Settings,
  server: { path: string; logLevel: string; trace: string },
): ClientFacts {
  const scopes = (settings.filtering as unknown as { scopes?: unknown }).scopes;
  return {
    showScanningProgress: scanProgressMode(settings),
    statusBarClickBehaviour: statusBarClickBehaviour(settings),
    buttons: buttons(settings),
    scopes: Array.isArray(scopes) ? scopes.length : 0,
    serverPathSet: server.path.trim() !== '',
    serverLogLevel: server.logLevel,
    traceServer: server.trace,
  };
}

export function buildSnapshot(parts: {
  now: Date;
  extension: ExtensionFacts;
  serverProcess: ServerProcessInfo;
  /** The server's answer, or why there is none. */
  server: ScanDiagnosticsResult | string;
  home: string;
}): Snapshot {
  const { now, extension, serverProcess, server, home } = parts;
  const snapshot: Snapshot = {
    schemaVersion: 1,
    generatedAt: now.toISOString().replace(/\.\d+Z$/, 'Z'),
    extension,
    serverProcess,
    server: typeof server === 'string' ? null : server,
    serverUnavailable: typeof server === 'string' ? server : null,
  };
  return redactHome(snapshot, home) as Snapshot;
}

/** The document name, in local time. */
export function snapshotName(now: Date): string {
  const two = (n: number) => String(n).padStart(2, '0');
  const date = `${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}`;
  const time = `${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
  return `clippings-scan-diagnostics-${date}-${time}.json`;
}

/** `homeRelative` on every string in `value`, object keys excluded. */
function redactHome(value: unknown, home: string): unknown {
  if (typeof value === 'string') return homeRelative(value, home);
  if (Array.isArray(value)) return value.map((v) => redactHome(v, home));
  if (typeof value !== 'object' || value === null) return value;
  return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, redactHome(v, home)]));
}

const NAME_CHAR = /[\p{Alphabetic}\p{N}_.-]/u;

/**
 * Replaces the home directory with `~` wherever a path in `text` starts with
 * it. The same rule as `home_relative` in `scan_diagnostics.rs`: a longer name
 * (`/Users/gina` against `/Users/g`) or a longer path (`/mnt/Users/g`) is not
 * the home directory, and a Windows home matches with either separator and in
 * either case of its drive letter.
 */
export function homeRelative(text: string, home: string): string {
  const base = home.replace(/[/\\]+$/, '');
  if (base.length < 2) return text;
  let out = '';
  let before = '';
  let rest = text;
  while (rest !== '') {
    const startsPath = before === '' || !(NAME_CHAR.test(before) || before === '/' || before === '\\');
    const after = startsPath ? stripHome(rest, base) : undefined;
    if (after !== undefined && !NAME_CHAR.test(firstChar(after))) {
      out += '~';
      before = base.slice(-1);
      rest = after;
    } else {
      before = firstChar(rest);
      out += before;
      rest = rest.slice(before.length);
    }
  }
  return out;
}

/** The first character, a surrogate pair whole; empty for an empty string. */
function firstChar(text: string): string {
  const code = text.codePointAt(0);
  return code === undefined ? '' : String.fromCodePoint(code);
}

/**
 * `text` after a leading `home`. A Windows home (`C:\...`) matches its drive
 * letter in either case, and each of its separators matches `/`, `\` or the
 * `\\` of a Debug-formatted path. Everything else matches exactly.
 */
function stripHome(text: string, home: string): string | undefined {
  if (!/^[a-z]:/i.test(home)) return text.startsWith(home) ? text.slice(home.length) : undefined;
  if (text.charAt(0).toLowerCase() !== home.charAt(0).toLowerCase()) return undefined;
  let at = 1;
  for (const c of home.slice(1)) {
    if (c === '/' || c === '\\') {
      if (text.startsWith('\\\\', at)) at += 2;
      else if (text[at] === '/' || text[at] === '\\') at += 1;
      else return undefined;
    } else if (text.startsWith(c, at)) {
      at += c.length;
    } else {
      return undefined;
    }
  }
  return text.slice(at);
}
