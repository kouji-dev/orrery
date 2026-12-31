// What the desktop app's own shell uses from nsh beyond what extensions' views get through
// @getorrery/app (../../app-sdk-ts/types/nsh.d.ts): the host channel, the window's size,
// the terminal component and timers. Hand-written from https://nsh.dev/modules/nsh (0.6.1);
// loose on purpose, like the SDK's stand-in, until nsh's own `.nsh/types` are used.
declare module "nsh" {
  export const host: {
    /** Ends after 30 s; `timeout: 0` waits for as long as it takes. */
    call(name: string, data?: unknown, options?: { timeout?: number }): Promise<unknown>;
    post(name: string, data?: unknown): void;
    on(name: string, cb: (data: any) => void): () => void;
    params: Record<string, unknown>;
  };
  export function windowSize(): { width: number; height: number };
}

declare module "nsh/base" {
  export const Terminal: (props: any) => unknown;
}

/** Charts drawn natively (nsh-base `src/plot`). */
declare module "nsh/base/plot" {
  export const Plot: (props: any) => unknown;
  export const Bar: (props: any) => unknown;
  export const PlotAxis: (props: any) => unknown;
  export const Grid: (props: any) => unknown;
}

declare function setTimeout(fn: () => void, ms?: number): number;
declare function setInterval(fn: () => void, ms?: number): number;
declare function clearTimeout(id: number | undefined): void;
