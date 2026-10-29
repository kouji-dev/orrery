import type { ChildProcess } from "node:child_process";

export const WEB: string;
export const REPO: string;
export const MAGIC_LINK: RegExp;

export interface StackOptions {
  webPort?: number;
  cloudPort?: number;
  relayPort?: number;
  dataDir?: string;
  webHost?: string;
  skipBuild?: boolean;
  /** More variables for `orrery-cloud`. */
  cloudEnv?: Record<string, string>;
}

export interface StackEnv {
  webUrl: string;
  cloudUrl: string;
  relayUrl: string;
  relayToken: string;
  dataDir: string;
  ports: { web: number; cloud: number; relay: number };
  cloud: Record<string, string>;
}

export type OnLine = (tag: string, line: string) => void;

export function stackEnv(opts?: StackOptions): StackEnv;
export function targetDir(): string;
export function build(packages: string[], opts?: { quiet?: boolean; features?: string[] }): void;
export function binary(name: string): string;
export function orreryCopy(dir: string): string;
export function privateCopy(name: string, dir: string, as?: string): string;
export function start(tag: string, cmd: string, args: string[], opts?: { env?: Record<string, string>; cwd?: string; onLine?: OnLine }): ChildProcess;
export function waitHttp(url: string, ms?: number): Promise<void>;
export function startServers(
  opts?: StackOptions,
  onLine?: OnLine,
): Promise<{ env: StackEnv; cloud: ChildProcess; relay: ChildProcess; procs: ChildProcess[]; stop: () => void }>;
export function existsSync(path: string): boolean;
