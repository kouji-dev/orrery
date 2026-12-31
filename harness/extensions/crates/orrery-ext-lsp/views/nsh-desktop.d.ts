// shortcut: the part of nsh 0.6.1's `nsh/desktop` this view uses, typed by hand as `app-sdk-ts/types/nsh.d.ts` is;
// point tsconfig at the generated `.nsh/types` when the build writes them.
declare module "nsh/desktop" {
  export const Application: {
    /** The view is stopped (a reload, its pane closed, the app's end): heard, and waited for 200 ms, before it is freed. */
    on(event: "quit", listener: () => void): () => void;
  };
}
