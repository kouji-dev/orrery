/**
 * `@getorrery/chat` — the Orrery chat as Angular + kouji-ui components, written
 * once for the desktop app and the web app (platform decision 0002, plans 05 and 06).
 *
 * ```ts
 * import { AguiSession } from "@getorrery/client";
 * import { OrreryChatComponent, OrrerySessionRailComponent, sessionConnection } from "@getorrery/chat";
 *
 * const session = AguiSession.connect("wss://relay.example/attach");
 * connection = sessionConnection(session, "cloud-orrery-1/api-refactor");
 * ```
 * ```html
 * <orrery-chat [connection]="connection" (ready)="state = $event">
 *   <orrery-session-rail [state]="state" [openIn]="['cloud-orrery-1', 'this browser']" />
 * </orrery-chat>
 * ```
 */

export * from "./lib/connection";
export * from "./lib/tier1";
export * from "./lib/transcript";
export * from "./lib/rail";
export * from "./lib/chat-state";
export { type ChatHead, bannerNode, chatHead } from "./lib/head";
export { type ChatTheme, TOKENS_CSS, animTheme, hostTheme, pageTheme } from "./lib/theme";
export { OrreryChatComponent } from "./lib/chat.component";
export { OrrerySessionRailComponent } from "./lib/session-rail.component";
export { OrreryConsentComponent, CONSENT_KEYS } from "./lib/consent.component";
export { type ChatVariant, EDIT_CHIPS, type MessageAction, OrreryTranscriptItemComponent } from "./lib/transcript-item.component";
export { type ChatReview, type ChatReviewFile, type ChatReviewRow, OrreryReviewCardComponent, reviewTitle } from "./lib/review-card.component";
export { OrreryMarkComponent } from "./lib/mark.component";
export { OrreryMarkdownComponent } from "./lib/markdown.component";
export { HANDOFF_REQUEST, OrreryKeptSessionComponent, keptItems } from "./lib/kept.component";
export { sameData, share, shareByKey } from "./lib/share";
export { OrrerySurfaceComponent, type SurfaceLike } from "./lib/surface.component";
export { OrreryUiNodeComponent, type UiAction } from "./lib/ui-node.component";
export { OrreryExtensionsComponent, type ExtensionsProps } from "./lib/extensions.component";
export { OrreryPlacedComponent, OrreryPlacedSheetComponent, type PlacedSheetData, ownerLabel } from "./lib/placed.component";
export {
  type Bound,
  CATALOG_DATA,
  CATALOG_TOUCH,
  CatalogView,
  OrreryCatalogNodeComponent,
  OrreryComponentComponent,
  bindComponent,
  componentOwner,
  loadBinder,
} from "./lib/catalog.component";
export { type DataRoot, dataAt, foldData } from "./lib/data";
export { NATIVE_KINDS, type PlacedView, placedView, propsText, textForm } from "./lib/text-form";
export { type ChartInk, chartOption } from "./lib/chart";
export { BAND_ROWS } from "./lib/chat.component";
