// shortcut: a hand-written stand-in for nsh 0.6.1's own declarations, so this package and its examples
// type-check without the nsh CLI. Props are loose (`any`). Upgrade: point tsconfig at the `.nsh/types` that
// `nsh check` writes once the app's build (harness/clients/app) generates them, and delete this file.
// Signatures below are copied from https://nsh.dev/modules/nsh (0.6.1).

declare module "nsh/jsx-runtime" {
  export namespace JSX {
    type Element = unknown;
    interface IntrinsicElements {}
    interface ElementChildrenAttribute {
      children: {};
    }
  }
}

declare module "nsh" {
  import type { JSX } from "nsh/jsx-runtime";
  export type { JSX };

  export type Component<P = {}> = (props: P) => JSX.Element;
  type AnyComponent = (props: any) => JSX.Element;

  export interface SignalOptions<T> {
    equals?: false | ((a: T, b: T) => boolean);
  }
  export interface Signal<T> {
    (): T;
    set(value: T): void;
    update(fn: (value: T) => T): void;
  }
  export type Accessor<T> = () => T;

  export function signal<T>(value: T, options?: SignalOptions<T>): Signal<T>;
  export function signal<T = undefined>(): Signal<T | undefined>;
  export function computed<T>(fn: (previous: T | undefined) => T, options?: SignalOptions<T>): Accessor<T>;
  export function effect(fn: () => void): void;
  export function batch<T>(fn: () => T): T;
  export function untracked<T>(fn: () => T): T;
  export function cleanup(fn: () => void): void;
  export function mount<P extends object>(app: Component<P>, props?: P): () => void;

  export interface KeyBindingOptions {
    when?: "always" | "notEditing";
    repeat?: boolean;
    passThrough?: boolean;
    forFocus?: boolean;
  }
  type KeyHandler = (e: { keystroke: string }) => void;
  export const keymap: {
    bind(keystroke: string, handler: KeyHandler, options?: KeyBindingOptions): () => void;
    bind(bindings: Record<string, KeyHandler>, options?: KeyBindingOptions): () => void;
  };

  export const ErrorBoundary: (props: {
    fallback: JSX.Element | ((error: unknown, reset: () => void) => JSX.Element);
    children?: JSX.Element;
  }) => JSX.Element;
  export const View: AnyComponent;
  export const Text: AnyComponent;
  export const Scroll: AnyComponent;
  export const List: AnyComponent;
  export const Image: AnyComponent;
  export const Canvas: AnyComponent;
  export const WebView: AnyComponent;
  export const Overlay: AnyComponent;
}

declare module "nsh/base" {
  type AnyComponent = (props: any) => unknown;
  export const Accordion: AnyComponent;
  export const AlertDialog: AnyComponent;
  export const Avatar: AnyComponent;
  export const AvatarGroup: AnyComponent;
  export const Button: AnyComponent;
  export const Checkbox: AnyComponent;
  export const Collapsible: AnyComponent;
  export const ContextMenu: AnyComponent;
  export const DataTable: AnyComponent;
  export const Dialog: AnyComponent;
  export const DiffView: AnyComponent;
  export const Editor: AnyComponent;
  export const HoverCard: AnyComponent;
  export const Input: AnyComponent;
  export const Link: AnyComponent;
  export const Menu: AnyComponent;
  export const MenuItem: AnyComponent;
  export const MenuSeparator: AnyComponent;
  export const NumberInput: AnyComponent;
  export const Pagination: AnyComponent;
  export const Popover: AnyComponent;
  export const Progress: AnyComponent;
  export const Radio: AnyComponent;
  export const RadioGroup: AnyComponent;
  export const ResizablePanel: AnyComponent;
  export const ResizablePanelGroup: AnyComponent;
  export const Scrollbar: AnyComponent;
  export const Select: AnyComponent;
  export const Sheet: AnyComponent;
  export const Slider: AnyComponent;
  export const SplitView: AnyComponent;
  export const Submenu: AnyComponent;
  export const Switch: AnyComponent;
  export const Tab: AnyComponent;
  export const Table: AnyComponent;
  export const Tabs: AnyComponent;
  export const TextView: AnyComponent;
  export const Toast: AnyComponent;
  export const Toggle: AnyComponent;
  export const ToggleGroup: AnyComponent;
  export const Toolbar: AnyComponent;
  export const ToolbarGroup: AnyComponent;
  export const ToolbarSeparator: AnyComponent;
  export const Tooltip: AnyComponent;
  export const Tree: AnyComponent;
}

// nsh's TSX globals.
/** Shows `children` while `when` holds. A function child runs once: read signals in a JSX expression instead. */
declare const If: <T>(props: { when: T | undefined | null | false; else?: unknown; children: unknown }) => unknown;
declare const Each: <T>(props: { of: readonly T[]; key?: ((item: T) => unknown) | "index"; children: (item: () => T, index: () => number) => unknown }) => unknown;
