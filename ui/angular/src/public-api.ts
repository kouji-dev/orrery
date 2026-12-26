/**
 * `@getorrery/ui` — the shared Angular components of every Orrery front end (decision 0010): the desktop app,
 * Cloud web / phone and `@getorrery/chat`. Standalone, signal-based, OnPush; they draw the `.o-*`
 * classes of `@getorrery/styles` and wrap kouji-ui wherever kouji-ui has the primitive.
 *
 * ```ts
 * import { OrrChangesPanelComponent, fileLines, provideOrreryIcons } from "@getorrery/ui";
 * ```
 * ```html
 * <orr-changes-panel [files]="files" [(state)]="changes" reviewTitle="Review · stripe-retry" commentable (comment)="send($event)" />
 * ```
 */

// icon
export { ICONS } from "./lib/icon/icons";
export { ICON_ALIASES, type IconSize, OrrIconComponent, iconName, iconNames, iconSvg, provideOrreryIcons } from "./lib/icon/icon.component";

// status and labels
export {
  type BadgeTone,
  type DotState,
  type MeterTone,
  OrrAddDelComponent,
  OrrAvatarComponent,
  OrrBadgeComponent,
  OrrChipComponent,
  OrrDotComponent,
  OrrMeterComponent,
  OrrPillComponent,
  OrrRingComponent,
  OrrStateComponent,
  VCS_STATE_NAMES,
  initials,
  meterTone,
  nameTone,
} from "./lib/status/status.components";
export { KBD_INLINE_CONTEXT, OrrKbdComponent, splitKeys } from "./lib/status/kbd.component";
export { OrrToolBadgeComponent, TOOL_GLYPHS, TOOL_ICONS } from "./lib/status/tool-badge.component";

// containers
export {
  type DialogCloseReason,
  OrrDialogActionsDirective,
  OrrDialogFootDirective,
  OrrDialogShellComponent,
  OrrDialogTitleDirective,
  OrrSheetShellComponent,
} from "./lib/containers/dialog-shell.component";
export {
  OrrCardActionsDirective,
  OrrCardComponent,
  OrrCardFootDirective,
  OrrEmptyActionDirective,
  OrrEmptyComponent,
  OrrSearchPillComponent,
  OrrSettingGroupComponent,
  OrrSettingRowComponent,
  OrrSkeletonComponent,
  OrrSpinnerComponent,
} from "./lib/containers/containers.components";
export { OrrPaneResizerComponent } from "./lib/containers/pane-resizer.component";

// controls (kouji-ui with Orrery's shapes)
export {
  OrrSegComponent,
  OrrSelectComponent,
  type SegOption,
  type SelectGroup,
  type SelectOption,
  type SelectRun,
  SELECT_SEARCH_FROM,
  selectRuns,
} from "./lib/controls/controls.components";
export { OrrChoiceComponent, OrrChoicesComponent } from "./lib/controls/choice.component";

// changes and code
export { type ChangedFile, type FileListMode, type FileRow, type TreeMove, fileOrder, fileRows, sameChangedFile, sameChangedFiles, sameRows, treeKey } from "./lib/changes/file-tree";
export { OrrFileTreeComponent } from "./lib/changes/file-tree.component";
export {
  type DiffBlock,
  type DiffLine,
  type DiffLineKind,
  changeRange,
  changeStarts,
  diffLines,
  diffStat,
  fileLines,
  foldBlocks,
  hunks,
  parseUnified,
  sameLines,
} from "./lib/diff/diff-model";
export { type DiffComment, OrrDiffComponent, lineNo, stepChange } from "./lib/diff/diff.component";
export { OrrCodeComponent, lineSet } from "./lib/code/code.component";
export { type MonacoDiffReady, OrrMonacoDiffComponent } from "./lib/code/monaco-diff.component";
export {
  type MonacoApi,
  applyMonacoTheme,
  diffOverviewRulerOptions,
  langId,
  loadMonaco,
  setMonacoWorker,
  monacoLanguage,
  monacoLanguageFor,
  monacoScrollbarOptions,
} from "./lib/code/monaco";
export {
  type CommentHost,
  type MonacoReviewApi,
  type ReviewCommentLite,
  attachReviewComments,
  clampComments,
} from "./lib/code/review-comments.monaco";

// composites
export { ChangesReview, type ReviewFile, sameReviewFiles } from "./lib/changes/changes-review";
export { type ChangesExpandContext, OrrChangesExpandComponent, isTyping, newSideLine } from "./lib/changes/changes-expand.component";
export { type ChangesState, OrrChangesPanelComponent, nextChangesState } from "./lib/changes/changes-panel.component";
export { ORRERY_LOGO, type LogoOptions, OrrLogoComponent, type OrrLogoName, type OrrLogoState, type OrrLogoType, logoMarkup } from "./lib/logo/logo.component";
export { OrrLogo } from "./lib/logo/logo-art";
