/**
 * `@getorrery/anim`: draws an animated vector in a terminal (decision 0043, plan 38).
 *
 * Give it a definition (`orrery.ui.anim`, from `@getorrery/client`'s store) and a
 * state; it draws any of them, with no mark logic of its own:
 *
 * * [`probe`] / [`resolve`]: which inline-image protocol the terminal speaks and its cell size.
 * * [`choose`]: image, pixel or glyphs.
 * * [`svgFor`], [`rasterize`], [`sixel`] / [`kitty`] / [`iterm2`]: the image path.
 * * [`ImageLayer`]: puts images over a TUI's reserved cell boxes, out of band.
 * * [`pixelCells`], [`glyphAt`]: the fallbacks, from the definition.
 * * [`frameIndex`]: which frame at what time.
 */

export * from "./detect.js";
export * from "./encode.js";
export * from "./fallback.js";
export * from "./layer.js";
export * from "./mode.js";
export * from "./player.js";
export * from "./raster.js";
export * from "./svg.js";
