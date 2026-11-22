// `@getorrery/app/ui`: the nsh components a view draws with, re-exported from the one nsh the app pins
// (=0.6.1, harness decision 0141 §3). A view imports from here, never from `nsh` directly, so a bump of
// nsh changes this list in one place. Names from https://nsh.dev/modules and https://nsh.dev/elements (0.6.1).
// `If` and `Each` are globals in nsh's TSX: no import.

/** The nsh version these names are pinned to. */
export const NSH_VERSION = "0.6.1";

export {
  // Primitives.
  ErrorBoundary,
  View,
  Text,
  Scroll,
  List,
  Image,
  Canvas,
  Overlay,
  // Reactivity.
  signal,
  computed,
  effect,
  batch,
  untracked,
  cleanup,
  // Keys: `keymap.bind("s", handler, { when: "notEditing" })`.
  keymap,
} from "nsh";
export type { Component } from "nsh";

export {
  Accordion,
  AlertDialog,
  Avatar,
  AvatarGroup,
  Button,
  Checkbox,
  Collapsible,
  ContextMenu,
  DataTable,
  Dialog,
  DiffView,
  Editor,
  HoverCard,
  Input,
  Link,
  Menu,
  MenuItem,
  MenuSeparator,
  NumberInput,
  Pagination,
  Popover,
  Progress,
  Radio,
  RadioGroup,
  ResizablePanel,
  ResizablePanelGroup,
  Scrollbar,
  Select,
  Sheet,
  Slider,
  SplitView,
  Submenu,
  Switch,
  Tab,
  Table,
  Tabs,
  TextView,
  Toast,
  Toggle,
  ToggleGroup,
  Toolbar,
  ToolbarGroup,
  ToolbarSeparator,
  Tooltip,
  Tree,
} from "nsh/base";
