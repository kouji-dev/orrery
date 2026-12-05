// shortcut: the part of nsh 0.6.1's `nsh/desktop` the shell uses, typed by hand as `app-sdk-ts/types/nsh.d.ts` is;
// point tsconfig at the generated `.nsh/types` when the build writes them.
declare module "nsh/desktop" {
  export type MenuItem = { type: "separator" } | { label?: string; icon?: string; disabled?: boolean; onSelect?: () => void };
  export const Menu: {
    /** A context menu at `at` (window points), else at the pointer; resolves once it closes. */
    popup(items: readonly (MenuItem | null | undefined | false)[], at?: { x: number; y: number }): Promise<void>;
  };
}
