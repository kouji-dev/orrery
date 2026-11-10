/* Orrery design system — web components (v1, 2026-10-13).
   Custom elements, prefix orr-. Shadow DOM + <slot>s: light-DOM children (React-owned) are never touched.
   Each shadow root adopts the embedded components.css (no URL); tokens inherit through the shadow boundary.
   Attributes are strings, booleans present/absent. Events: CustomEvent, bubbles + composed:
     orr-change {value}   orr-close   orr-select {value | path | line}   (+ orr-submit / orr-stop on orr-composer)
   Keys are handled inside each component only; there is no global keydown listener. No dependencies. */
(() => {
  if (window.customElements && customElements.get('orr-button')) return;

  /* The component CSS is EMBEDDED, not linked: the canvas serves each artboard and its files from blob: URLs,
     so no relative or derived URL resolves inside a shadow root. Every shadow root adopts ONE constructed sheet
     built from this text. Source of truth: components.css; re-embed with `node embed-css.mjs` after editing it. */
  /*@embedded-css-start*/
  const COMPONENT_CSS = "[class^=\"o-\"], [class*=\" o-\"], .o-kbd > kbd { -webkit-text-fill-color: currentColor; } .o-icon { display: inline-block; width: 16px; height: 16px; flex-shrink: 0; vertical-align: middle; color: currentColor; } .o-icon--sm { width: 14px; height: 14px; } .o-icon--lg { width: 20px; height: 20px; } .o-icon svg { width: 100%; height: 100%; display: block; fill: none; stroke: currentColor; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; } .o-btn { --b-bg: var(--ui-fill); --b-fg: var(--ui-on-fill); --b-bd: transparent; display: inline-flex; align-items: center; justify-content: center; gap: var(--sp-3); height: var(--ctl-h); padding: 0 var(--sp-5); border: 1px solid var(--b-bd); border-radius: var(--btn-r, var(--r-sm)); background: var(--b-bg); color: var(--b-fg); font-family: var(--font-ui) !important; font-size: var(--fs-body) !important; font-weight: var(--fw-normal) !important; font-style: normal !important; line-height: normal !important; letter-spacing: normal !important; text-transform: none !important; -webkit-text-fill-color: currentColor !important; -webkit-font-smoothing: antialiased; white-space: nowrap; text-decoration: none; cursor: pointer; user-select: none; transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease), filter var(--dur-fast) var(--ease); } .o-btn:hover { text-decoration: none; } .o-btn:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-btn--default, .o-btn:not([class*=\"o-btn--outline\"]):not([class*=\"o-btn--ghost\"]):not([class*=\"o-btn--destructive\"]):not([class*=\"o-btn--danger\"]):not([class*=\"o-btn--link\"]):not([class*=\"o-btn--caption\"]) { font-weight: var(--fw-strong) !important; } .o-btn--default:hover, .o-btn:not([class*=\"o-btn--\"]):hover { filter: brightness(1.06); } .o-btn--default:active, .o-btn:not([class*=\"o-btn--\"]):active { filter: brightness(0.96); } .o-btn--outline { --b-bg: transparent; --b-fg: var(--ink-2); --b-bd: var(--hair); } .o-btn--outline:hover { --b-bd: var(--hair-2); } .o-btn--ghost { --b-bg: transparent; --b-fg: var(--ink-2); --b-bd: transparent; } .o-btn--ghost:hover { --b-bg: var(--panel-3); --b-fg: var(--ink); } .o-btn--destructive { --b-bg: transparent; --b-fg: var(--st-blocked); --b-bd: transparent; } .o-btn--destructive:hover { --b-bg: color-mix(in oklch, var(--sem-del), transparent 88%); } .o-btn--danger { --b-bg: var(--sem-del); --b-fg: var(--on-solid); } .o-btn--danger:hover { filter: brightness(1.06); } .o-btn--link { --b-bg: transparent; --b-fg: var(--ui-link); --b-bd: transparent; height: auto; padding: 0; border: 0; } .o-btn--link:hover { text-decoration: underline; text-underline-offset: 2px; --b-fg: var(--ink); } .o-btn--sm { height: var(--ctl-h-sm); padding: 0 var(--sp-4); font-size: var(--fs-badge) !important; gap: var(--sp-2); } .o-btn--lg { height: var(--ctl-h-lg); padding: 0 var(--sp-7); font-size: var(--fs-sm) !important; } .o-btn--tap { height: var(--tap); padding: 0 var(--sp-7); font-size: var(--fs-phone) !important; } .o-btn--icon { width: var(--ctl-h); padding: 0; } .o-btn--icon.o-btn--sm { width: var(--ctl-h-sm); } .o-btn--icon.o-btn--lg { width: var(--ctl-h-lg); } .o-btn--block { width: 100%; } .o-btn[aria-pressed=\"true\"] { --b-bg: var(--panel-3); --b-fg: var(--ink); --b-bd: var(--hair-2); } .o-btn[aria-pressed=\"true\"] svg { color: var(--ui-ink); } .o-btn--default[aria-pressed=\"true\"] { --b-bg: var(--ui-fill); --b-fg: var(--ui-on-fill); box-shadow: var(--glow); } .o-btn--default[aria-pressed=\"true\"] svg { color: inherit; } .o-btn:disabled, .o-btn[aria-disabled=\"true\"] { opacity: 0.4; cursor: default; pointer-events: none; filter: none; } .o-btn[aria-busy=\"true\"] { cursor: progress; pointer-events: none; } .o-btn[aria-busy=\"true\"] .o-spin { width: 1em; height: 1em; } .o-dot { --d: var(--st-idle); display: inline-block; width: 8px; height: 8px; border-radius: 50%; background: var(--d); flex-shrink: 0; vertical-align: middle; color: var(--d); } .o-dot--sm { width: 6px; height: 6px; } .o-dot--running { --d: var(--st-running); } .o-dot--waiting { --d: var(--st-waiting); } .o-dot--blocked { --d: var(--st-blocked); } .o-dot--done { --d: var(--st-done); } .o-dot--idle { --d: var(--st-idle); } .o-dot--online { --d: var(--st-online); } .o-dot--offline { --d: transparent; box-shadow: inset 0 0 0 1.5px var(--st-offline); } .o-dot--pulse { animation: o-pulse var(--dur-pulse) ease-in-out infinite, o-ring var(--dur-pulse) ease-out infinite; } .o-pill { --p: var(--st-idle); display: inline-flex; align-items: center; gap: var(--sp-3); height: 20px; padding: 0 var(--sp-4); border-radius: var(--r-pill); border: 1px solid color-mix(in oklch, var(--p), transparent 60%); background: color-mix(in oklch, var(--p), transparent 88%); color: var(--p); font: var(--fw-strong) var(--fs-badge) / 1 var(--font-ui); white-space: nowrap; } .o-pill::before { content: \"\"; width: 6px; height: 6px; border-radius: 50%; background: currentColor; } .o-pill--nodot::before { display: none; } .o-pill--running { --p: var(--st-running); } .o-pill--running::before { animation: o-pulse var(--dur-pulse) ease-in-out infinite; } .o-pill--waiting { --p: var(--st-waiting); } .o-pill--blocked { --p: var(--st-blocked); } .o-pill--done { --p: var(--st-done); } .o-pill--idle { --p: var(--ink-3); } .o-pill--online { --p: var(--st-online); } .o-pill--offline { --p: var(--ink-3); } .o-pill--offline::before { background: transparent; box-shadow: inset 0 0 0 1.5px currentColor; } .o-chip { display: inline-flex; align-items: center; gap: var(--sp-2); height: 22px; padding: 0 var(--sp-4); border-radius: var(--r-pill); border: 1px solid var(--hair); background: var(--panel-2); color: var(--ink-2); font-size: var(--fs-badge); white-space: nowrap; } .o-chip__x { display: inline-grid; place-items: center; width: 16px; height: 16px; margin-right: -4px; border: 0; border-radius: 50%; background: transparent; color: var(--ink-3); padding: 0; cursor: pointer; } .o-chip__x:hover { background: var(--panel-3); color: var(--ink); } .o-chip[aria-selected=\"true\"] { border-color: var(--ui-line); background: var(--ui-sel); color: var(--ink); } .o-kbd { display: inline-flex; gap: 3px; align-items: center; } .o-kbd > kbd, .o-kbd__key { display: inline-flex; align-items: center; justify-content: center; min-width: 18px; height: 18px; padding: 0 5px; background: var(--panel-2); border: 1px solid var(--hair-2); border-bottom-width: 2px; border-radius: 4px; color: var(--ink-2); font: var(--fw-medium) var(--fs-tag) / 1 var(--font-mono); } .o-kbd:not(:has(kbd, .o-kbd__key)) { min-width: 18px; height: 18px; padding: 0 5px; background: var(--panel-2); border: 1px solid var(--hair-2); border-bottom-width: 2px; border-radius: 4px; color: var(--ink-2); font: var(--fw-medium) var(--fs-tag) / 1 var(--font-mono); justify-content: center; } .o-badge { --t: var(--ink-3); display: inline-flex; align-items: center; justify-content: center; gap: 3px; min-width: 18px; height: 18px; padding: 0 6px; border-radius: var(--r-pill); background: color-mix(in oklch, var(--t), transparent 88%); color: var(--t); font: var(--fw-medium) var(--fs-badge) / 1 var(--font-ui); font-variant-numeric: tabular-nums; letter-spacing: normal; white-space: nowrap; } .o-badge--neutral { --t: var(--ink-2); background: var(--panel-2); box-shadow: inset 0 0 0 1px var(--hair); } .o-badge--add { --t: var(--sem-add); } .o-badge--del { --t: var(--sem-del); } .o-badge--attn { --t: var(--sem-attn); } .o-badge--change { --t: var(--sem-change); } .o-badge--live { --t: var(--sem-live); } .o-badge--accent { --t: var(--ui-ink); background: var(--ui-sel); } .o-badge--solid { background: var(--t); color: var(--on-solid); } .o-badge--mono { font-family: var(--font-mono); } .o-badge--square { border-radius: 4px; } .o-scrim { position: fixed; inset: 0; z-index: var(--z-dialog); display: grid; place-items: center; padding: var(--sp-7); background: var(--scrim); -webkit-backdrop-filter: blur(4px); backdrop-filter: blur(4px); animation: o-fade var(--dur) var(--ease); } .o-scrim--sheet { place-items: end center; padding: 0; } .o-dialog { position: relative; display: flex; flex-direction: column; width: 600px; max-width: calc(100vw - 32px); max-height: calc(100vh - 48px); background: var(--panel); color: var(--ink); border: 1px solid var(--hair-2); border-radius: var(--r-xl); box-shadow: var(--shadow); overflow: hidden; animation: o-rise var(--dur-enter) var(--ease); } .o-scrim > .o-dialog { max-width: calc(100% - 32px); max-height: calc(100% - 48px); } .o-dialog--sm { width: 480px; } .o-dialog--md { width: 600px; } .o-dialog--lg { width: 880px; } .o-dialog--xl { width: 1200px; } .o-dialog__head { display: flex; align-items: center; gap: 9px; padding: 14px 18px; } .o-dialog__title { flex: 1; min-width: 0; font-size: var(--fs-sm); font-weight: var(--fw-strong); } .o-dialog__sub { font-size: var(--fs-meta); color: var(--ink-4); } .o-dialog__ico { width: 26px; height: 26px; display: grid; place-items: center; border-radius: var(--r-md); background: var(--ui-sel); box-shadow: inset 0 0 0 1px var(--ui-sel-2); color: var(--ui-ink); flex-shrink: 0; } .o-dialog__ico--danger { background: var(--del-fill); box-shadow: inset 0 0 0 1px var(--del-line); color: var(--sem-del); } .o-dialog__body { flex: 1; min-height: 0; overflow: auto; padding: 0 18px 14px; display: flex; flex-direction: column; gap: 14px; font-size: var(--fs-body); line-height: 1.5; color: var(--ink-2); } .o-dialog__foot { display: flex; align-items: center; justify-content: flex-end; gap: var(--sp-4); padding: var(--sp-6) 18px 18px; } .o-dialog__foot > .o-hint, .o-dialog__foot > .meta { margin-right: auto; } .o-dialog__close { margin-left: auto; } .o-sheet { position: relative; display: flex; flex-direction: column; width: 100%; max-height: 86%; background: var(--panel); color: var(--ink); border: 1px solid var(--hair-2); border-bottom: 0; border-radius: var(--r-xl) var(--r-xl) 0 0; box-shadow: var(--shadow); animation: o-sheet-up var(--dur-enter) var(--ease); overflow: hidden; } .o-sheet::before { content: \"\"; display: block; width: 36px; height: 4px; margin: var(--sp-4) auto 0; border-radius: 2px; background: var(--hair-2); flex-shrink: 0; } .o-sheet__head { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-3) var(--sp-4) 0 var(--sp-7); min-height: var(--tap); } .o-sheet__title { flex: 1; min-width: 0; font-size: var(--fs-phone-title); font-weight: var(--fw-strong); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-sheet__body { flex: 1; min-height: 0; overflow: auto; padding: var(--sp-4) var(--sp-7) var(--sp-7); display: flex; flex-direction: column; gap: 14px; font-size: var(--fs-phone); } .o-sheet__foot { display: flex; gap: var(--sp-4); padding: var(--sp-4) var(--sp-7) max(var(--sp-9), env(safe-area-inset-bottom)); } .o-sheet__foot > * { flex: 1; } .o-tabs { display: flex; align-items: stretch; gap: var(--sp-1); border-bottom: 1px solid var(--hair); min-width: 0; overflow-x: auto; scrollbar-width: none; } .o-tab { position: relative; display: inline-flex; align-items: center; gap: var(--sp-3); height: 34px; padding: 0 var(--sp-5); border: 0; background: transparent; color: var(--ink-3); font: var(--fw-normal) var(--fs-body) / 1 var(--font-ui); white-space: nowrap; cursor: pointer; transition: color var(--dur-fast) var(--ease); } .o-tab:hover { color: var(--ink); } .o-tab[aria-selected=\"true\"] { color: var(--ink); font-weight: var(--fw-medium); } .o-tab[aria-selected=\"true\"]::after { content: \"\"; position: absolute; left: var(--sp-4); right: var(--sp-4); bottom: -1px; height: 2px; border-radius: 2px 2px 0 0; background: var(--ui-ind); } .o-tab:focus-visible { outline: none; box-shadow: inset var(--ui-ring); border-radius: var(--r-sm); } .o-tab:disabled { opacity: 0.45; cursor: not-allowed; } .o-seg { display: inline-flex; padding: var(--sp-1); gap: var(--sp-1); background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-md); flex-shrink: 0; } .o-seg__opt { display: inline-flex; align-items: center; justify-content: center; gap: var(--sp-2); height: var(--seg-h, var(--ctl-h-sm)); padding: 0 var(--seg-px, var(--sp-5)); border: 0; border-radius: var(--r-sm); background: transparent; color: var(--ink-3); font: var(--fw-normal) var(--seg-fs, var(--fs-badge)) / 1 var(--font-ui); letter-spacing: normal; white-space: nowrap; cursor: pointer; transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease); } .o-seg__opt:hover { background: var(--panel-3); color: var(--ink); } .o-seg__opt[aria-checked=\"true\"], .o-seg__opt[aria-pressed=\"true\"], .o-seg__opt[aria-selected=\"true\"] { background: var(--panel-3); color: var(--ink); box-shadow: 0 0 0 1px var(--hair-2); } .o-seg__opt:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-seg__opt:disabled { opacity: 0.45; cursor: not-allowed; } .o-seg--block { display: flex; --seg-flex: 1 1 0; } .o-seg--block .o-seg__opt { flex: 1; } .o-seg--tap { --seg-h: 36px; --seg-fs: var(--fs-body); } .o-field { display: flex; flex-direction: column; gap: var(--sp-3); min-width: 0; } .o-label { font-size: var(--fs-badge); letter-spacing: 0.12em; text-transform: uppercase; color: var(--ink-3); font-weight: var(--fw-medium); } .o-hint { font-size: var(--fs-badge); color: var(--ink-4); line-height: 1.45; } .o-error { font-size: var(--fs-badge); color: var(--sem-del); line-height: 1.45; display: flex; align-items: center; gap: var(--sp-2); } .o-input, .o-textarea, .o-select { width: 100%; min-width: 0; height: var(--ctl-h); padding: 0 var(--sp-5); background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); color: var(--ink); font: var(--fw-normal) var(--fs-body) / 1.4 var(--font-ui); outline: none; transition: border-color var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); } .o-input::placeholder, .o-textarea::placeholder { color: var(--ink-4); } .o-input:hover, .o-textarea:hover, .o-select:hover { border-color: var(--hair-2); } .o-input:focus, .o-textarea:focus, .o-select:focus, .o-input:focus-visible, .o-textarea:focus-visible, .o-select:focus-visible { border-color: var(--ui-focus); box-shadow: var(--ui-ring); } .o-input[aria-invalid=\"true\"], .o-textarea[aria-invalid=\"true\"], .o-select[aria-invalid=\"true\"], .o-field--error .o-input { border-color: var(--sem-del); box-shadow: 0 0 0 3px var(--del-fill); } .o-input:disabled, .o-textarea:disabled, .o-select:disabled { opacity: 0.5; cursor: not-allowed; } .o-input--mono, .o-textarea--mono { font-family: var(--font-mono); font-size: var(--fs-meta); } .o-input--lg { height: var(--ctl-h-lg); } .o-input--tap { height: var(--tap); font-size: var(--fs-phone); } .o-textarea { height: auto; min-height: 72px; padding: var(--sp-4) var(--sp-5); resize: vertical; line-height: 1.5; } .o-select { appearance: none; -webkit-appearance: none; cursor: pointer; padding-right: 28px; background-image: url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%238a8b8c' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E\"); background-repeat: no-repeat; background-position: right 8px center; background-size: 14px; } .o-input-wrap { position: relative; display: flex; align-items: center; } .o-input-wrap > .o-icon { position: absolute; left: var(--sp-5); color: var(--ink-3); pointer-events: none; } .o-input-wrap > .o-icon + .o-input { padding-left: 32px; } .o-switch { position: relative; display: inline-flex; align-items: center; gap: var(--sp-4); cursor: pointer; font-size: var(--fs-body); color: var(--ink); } .o-switch__track, .o-switch > input { appearance: none; -webkit-appearance: none; margin: 0; position: relative; width: 34px; height: 19px; flex-shrink: 0; border-radius: var(--r-pill); background: var(--panel-3); border: 1px solid var(--hair-2); cursor: pointer; transition: background var(--dur) var(--ease), border-color var(--dur) var(--ease); } .o-switch__track::after, .o-switch > input::after { content: \"\"; position: absolute; top: 1px; left: 1px; width: 15px; height: 15px; border-radius: 50%; background: var(--ink-3); box-shadow: var(--shadow-knob); transition: transform var(--dur) var(--ease), background var(--dur) var(--ease); } .o-switch[aria-checked=\"true\"] .o-switch__track, .o-switch > input:checked { background: var(--ui-fill); border-color: var(--ui-fill); } .o-switch[aria-checked=\"true\"] .o-switch__track::after, .o-switch > input:checked::after { transform: translateX(15px); background: var(--ui-on-fill); } .o-switch:focus-visible .o-switch__track, .o-switch > input:focus-visible { box-shadow: var(--ui-ring); outline: none; } .o-switch[aria-disabled=\"true\"], .o-switch:has(input:disabled) { opacity: 0.45; cursor: not-allowed; } .o-check { display: inline-flex; align-items: center; gap: var(--sp-4); cursor: pointer; font-size: var(--fs-body); color: var(--ink); } .o-check__box, .o-check > input { appearance: none; -webkit-appearance: none; margin: 0; position: relative; width: 16px; height: 16px; flex-shrink: 0; border-radius: 4px; border: 1px solid var(--hair-2); background: var(--panel-2); display: inline-grid; place-items: center; cursor: pointer; color: var(--ui-on-fill); transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease); } .o-check > input::after { content: \"\"; width: 9px; height: 5px; border: 2px solid currentColor; border-top: 0; border-right: 0; transform: translateY(-1px) rotate(-45deg); opacity: 0; } .o-check > input:checked::after { opacity: 1; } .o-check[aria-checked=\"true\"] .o-check__box, .o-check > input:checked { background: var(--ui-fill); border-color: var(--ui-fill); } .o-check[aria-checked=\"mixed\"] .o-check__box { background: var(--ui-fill); border-color: var(--ui-fill); } .o-check__box svg { width: 12px; height: 12px; stroke: currentColor; stroke-width: 2.5; fill: none; opacity: 0; } .o-check[aria-checked=\"true\"] .o-check__box svg { opacity: 1; } .o-check:hover .o-check__box, .o-check > input:hover { border-color: var(--ink-4); } .o-check:focus-visible .o-check__box, .o-check > input:focus-visible { box-shadow: var(--ui-ring); outline: none; } .o-check[aria-disabled=\"true\"], .o-check:has(input:disabled) { opacity: 0.45; cursor: not-allowed; } .o-menu { display: flex; flex-direction: column; min-width: 200px; padding: var(--sp-2); background: var(--elev); border: 1px solid var(--hair-2); border-radius: var(--r-md); box-shadow: var(--shadow); color: var(--ink); font-size: var(--fs-body); z-index: var(--z-dropdown); } .o-menu__item { display: flex; align-items: center; gap: var(--sp-4); height: 28px; padding: 0 var(--sp-4); border: 0; border-radius: var(--r-sm); background: transparent; color: var(--ink); font: inherit; text-align: left; white-space: nowrap; cursor: pointer; } .o-menu__item > .o-icon, .o-menu__item > orr-icon { color: var(--ink-3); } .o-menu__item:hover, .o-menu__item[data-active], .o-menu__item:focus-visible { background: var(--elev-hover); outline: none; } .o-menu__item:hover > .o-icon, .o-menu__item:hover > orr-icon { color: var(--ink); } .o-menu__item--danger, .o-menu__item--danger > .o-icon, .o-menu__item--danger > orr-icon { color: var(--sem-del); } .o-menu__item:disabled, .o-menu__item[aria-disabled=\"true\"] { opacity: 0.45; cursor: not-allowed; background: transparent; } .o-menu__item[aria-checked=\"true\"]::after { content: \"✓\"; margin-left: auto; color: var(--ui-ink); } .o-menu__key { margin-left: auto; padding-left: var(--sp-7); color: var(--ink-4); font: var(--fs-tag) var(--font-mono); } .o-menu__sep { height: 1px; margin: var(--sp-2) var(--sp-2); background: var(--hair); border: 0; } .o-menu__label { padding: var(--sp-3) var(--sp-4) var(--sp-2); font-size: var(--fs-micro); letter-spacing: 1.2px; text-transform: uppercase; color: var(--ink-4); } .o-tip { display: inline-block; max-width: 280px; padding: var(--sp-2) var(--sp-4); background: var(--elev); color: var(--ink); border: 1px solid var(--hair-2); border-radius: var(--r-sm); box-shadow: var(--shadow); font: var(--fs-badge) / 1.4 var(--font-ui); z-index: var(--z-tooltip); pointer-events: none; } .o-toast { --tt: var(--sem-change); display: flex; align-items: flex-start; gap: var(--sp-5); width: 380px; max-width: calc(100vw - 32px); padding: var(--sp-6) 14px; background: var(--elev); border: 1px solid var(--hair-2); border-radius: var(--r-lg); box-shadow: var(--shadow); color: var(--ink); font: var(--fs-meta) / 1.4 var(--font-ui); animation: o-rise var(--dur-enter) var(--ease); } .o-toast__ico { color: var(--tt); flex-shrink: 0; margin-top: 1px; } .o-toast__body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; color: var(--ink-2); } .o-toast__title { color: var(--ink); font-weight: var(--fw-medium); font-size: var(--fs-body); } .o-toast__actions { display: flex; gap: var(--sp-3); align-items: center; flex-shrink: 0; } .o-toast--info { --tt: var(--sem-change); } .o-toast--ok { --tt: var(--sem-add); } .o-toast--warn { --tt: var(--sem-attn); } .o-toast--error { --tt: var(--sem-del); border-color: var(--del-line); } .o-banner { --bt: var(--sem-change); display: flex; align-items: center; gap: var(--sp-5); padding: var(--sp-5) var(--sp-6); border: 1px solid color-mix(in oklch, var(--bt), transparent 60%); background: color-mix(in oklch, var(--bt), transparent 90%); border-radius: var(--r-md); color: var(--ink); font-size: var(--fs-meta); line-height: 1.45; } .o-banner > .o-icon:first-child, .o-banner > orr-icon:first-child { color: var(--bt); } .o-banner__body { flex: 1; min-width: 0; } .o-banner--info { --bt: var(--sem-change); } .o-banner--ok { --bt: var(--sem-add); } .o-banner--warn, .o-banner--attn { --bt: var(--sem-attn); } .o-banner--error { --bt: var(--sem-del); } .o-banner--accent { --bt: var(--accent); } .o-banner--flat { border-radius: 0; border-left: 0; border-right: 0; } .o-skel { display: block; height: 12px; border-radius: var(--r-sm); background: var(--panel-3); animation: o-shimmer 1.4s ease-in-out infinite; } .o-skel + .o-skel { margin-top: var(--sp-4); } .o-skel--line:last-child:not(:first-child) { width: 60%; } .o-skel--circle { border-radius: 50%; } .o-spin { --spin-w: 2px; display: inline-block; width: 16px; height: 16px; flex-shrink: 0; border-radius: 50%; background: conic-gradient(from 0deg, transparent 0 10%, var(--brand-1) 38%, var(--brand-2) 68%, var(--brand-3) 100%); -webkit-mask: radial-gradient(farthest-side, transparent calc(100% - var(--spin-w)), #000 calc(100% - var(--spin-w) + 0.5px)); mask: radial-gradient(farthest-side, transparent calc(100% - var(--spin-w)), #000 calc(100% - var(--spin-w) + 0.5px)); animation: o-spin 0.8s linear infinite; vertical-align: middle; } .o-spin--sm { width: 12px; height: 12px; --spin-w: 1.5px; } .o-spin--lg { width: 24px; height: 24px; --spin-w: 2.5px; } .o-btn .o-spin { background: none; -webkit-mask: none; mask: none; border: 2px solid color-mix(in oklch, currentColor, transparent 75%); border-top-color: currentColor; } .o-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: var(--sp-4); padding: var(--sp-11) var(--sp-9); text-align: center; color: var(--ink-3); } .o-empty__ico { width: 40px; height: 40px; display: grid; place-items: center; border-radius: var(--r-lg); background: var(--panel-2); border: 1px solid var(--hair); color: var(--ink-3); margin-bottom: var(--sp-2); } .o-empty__title { color: var(--ink); font-size: var(--fs-body); font-weight: var(--fw-medium); } .o-empty__body { font-size: var(--fs-meta); max-width: 360px; line-height: 1.5; } .o-empty__action { margin-top: var(--sp-4); display: flex; gap: var(--sp-4); } .o-empty--line { flex-direction: row; justify-content: flex-start; padding: var(--sp-4) 0; text-align: left; font-size: var(--fs-meta); } .o-card { display: flex; flex-direction: column; background: var(--panel); border: 1px solid var(--hair); border-radius: var(--r-lg); min-width: 0; overflow: hidden; } .o-card__head { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-6) var(--sp-7); border-bottom: 1px solid var(--hair); font-weight: var(--fw-medium); } .o-card__title { flex: 1; min-width: 0; font-weight: var(--fw-medium); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-card__body { padding: var(--sp-7); display: flex; flex-direction: column; gap: var(--sp-6); min-width: 0; } .o-card__foot { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-5) var(--sp-7); border-top: 1px solid var(--hair); } .o-card--hover { cursor: pointer; transition: border-color var(--dur-fast) var(--ease); } .o-card--hover:hover { border-color: var(--hair-2); } .o-card[aria-selected=\"true\"] { border-color: var(--ui-line); box-shadow: var(--glow); } .o-set-row { display: flex; align-items: flex-start; gap: var(--sp-7); padding: var(--sp-5) 0; min-width: 0; } .o-set-row--wide { flex-direction: column; gap: var(--sp-3); } .o-set-row--dis { opacity: 0.45; pointer-events: none; } .o-set-row__text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: var(--sp-1); } .o-set-row__label { display: flex; align-items: center; gap: var(--sp-4); color: var(--ink); font-size: var(--fs-body); font-weight: var(--fw-medium); line-height: 1.2; } .o-set-row__hint { max-width: 46ch; color: var(--ink-3); font-size: var(--fs-meta); line-height: 1.5; } .o-set-row__hint code { color: var(--ink-3); background: var(--panel-2); padding: 0 var(--sp-2); border: 0; border-radius: 4px; } .o-set-row__key { font-family: var(--font-mono); font-size: var(--fs-badge); color: var(--ink-4); letter-spacing: normal; } .o-set-row__ctl { flex: none; display: flex; align-items: center; gap: var(--sp-4); padding-top: 1px; } .o-set-row--wide .o-set-row__ctl { width: 100%; padding-top: 0; } .o-set-group { padding: var(--sp-7) 0; border-bottom: 1px solid var(--hair); } .o-set-group:last-child { border-bottom: 0; } .o-set-group__head { display: flex; align-items: center; gap: var(--sp-4); margin: 0 0 var(--sp-3); color: var(--ink-3); font-size: var(--fs-badge); font-weight: var(--fw-normal); text-transform: uppercase; letter-spacing: 0.12em; } .o-set-group__head::after { content: \"\"; flex: 1; height: 1px; background: var(--hair); } .o-list { display: flex; flex-direction: column; gap: 1px; min-width: 0; } .o-list--boxed { border: 1px solid var(--hair); border-radius: var(--r-lg); background: var(--panel); padding: var(--sp-2); } .o-list--rows { gap: 0; } .o-list--rows > .o-item { border-radius: 0; border-bottom: 1px solid var(--hair); } .o-item { display: flex; align-items: center; gap: var(--sp-4); min-height: var(--row-h); padding: var(--sp-2) var(--sp-4); border: 0; border-radius: var(--r-sm); background: transparent; color: var(--ink-2); font: var(--fs-body) / 1.35 var(--font-ui); text-align: left; text-decoration: none; cursor: pointer; width: 100%; min-width: 0; } .o-item > .o-icon, .o-item > orr-icon { color: var(--ink-3); } .o-item:hover { background: var(--panel-3); color: var(--ink); text-decoration: none; } .o-item[aria-selected=\"true\"], .o-item[aria-current=\"page\"] { background: var(--ui-sel); color: var(--ink); font-weight: var(--fw-medium); } .o-item[aria-selected=\"true\"] > .o-icon, .o-item[aria-selected=\"true\"] > orr-icon { color: var(--ui-ink); } .o-item:focus-visible { outline: none; box-shadow: inset var(--ui-ring); } .o-item[aria-disabled=\"true\"] { opacity: 0.45; cursor: not-allowed; } .o-item__text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; } .o-item__title { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-item__sub { font-size: var(--fs-badge); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: var(--fw-normal); } .o-item__meta { margin-left: auto; flex-shrink: 0; font-size: var(--fs-meta); color: var(--ink-4); font-variant-numeric: tabular-nums; font-weight: var(--fw-normal); } .o-item--tap { min-height: var(--tap); font-size: var(--fs-phone); } .o-avatar { --av: var(--id-1); display: inline-grid; place-items: center; width: 24px; height: 24px; flex-shrink: 0; border-radius: 50%; background: color-mix(in oklch, var(--av), transparent 78%); box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--av), transparent 50%); color: var(--av); font: var(--fw-strong) var(--fs-tag) / 1 var(--font-ui); text-transform: uppercase; user-select: none; } .o-avatar--sm { width: 18px; height: 18px; font-size: 9px; } .o-avatar--lg { width: 32px; height: 32px; font-size: var(--fs-badge); } .o-avatar--sq { border-radius: var(--r-sm); } .o-avatar--1 { --av: var(--id-1); } .o-avatar--2 { --av: var(--id-2); } .o-avatar--3 { --av: var(--id-3); } .o-avatar--4 { --av: var(--id-4); } .o-avatar--5 { --av: var(--id-5); } .o-avatar--6 { --av: var(--id-6); } .o-avatar--7 { --av: var(--id-7); } .o-mark { display: inline-block; width: 24px; height: 24px; flex-shrink: 0; vertical-align: middle; } .o-mark svg { width: 100%; height: 100%; display: block; } .o-mark--plate { border-radius: 22%; background: var(--brand-plate); } .o-wordmark { font: var(--fw-medium) var(--fs-md) / 1 var(--font-brand); letter-spacing: -0.3px; color: var(--ink); } .o-meter { --v: 0%; --m: var(--ui-meter); position: relative; display: block; width: 100%; height: 4px; border-radius: var(--r-pill); background: var(--panel-3); overflow: hidden; } .o-meter::after, .o-meter__fill { content: \"\"; position: absolute; inset: 0 auto 0 0; width: var(--v); border-radius: inherit; background: var(--m); transition: width var(--dur-slow) var(--ease); } .o-meter--attn { --m: var(--sem-attn); } .o-meter--danger { --m: var(--sem-del); } .o-meter--ok { --m: var(--sem-add); } .o-meter--lg { height: 6px; } .o-meter-row { display: flex; align-items: center; gap: var(--sp-4); font-size: var(--fs-meta); color: var(--ink-3); font-variant-numeric: tabular-nums; } .o-tree { display: flex; flex-direction: column; min-width: 0; font: var(--fs-label) / 1 var(--font-ui); padding: var(--sp-2) 0; } .o-tree:focus-visible { outline: none; box-shadow: inset var(--ui-ring); } .o-tree__row { --indent: 0; display: flex; align-items: center; gap: var(--sp-3); height: var(--tree-row-h); padding: 0 var(--sp-5) 0 calc(var(--sp-5) + var(--indent) * 14px); border: 0; border-left: 2px solid transparent; background: transparent; color: var(--ink-2); font: inherit; text-align: left; white-space: nowrap; cursor: pointer; width: 100%; min-width: 0; } .o-tree__row:hover { background: var(--panel-3); color: var(--ink); } .o-tree__row[aria-selected=\"true\"] { background: var(--ui-sel); color: var(--ink); border-left-color: var(--ui-ind); } .o-tree__row[data-focus] { box-shadow: inset 0 0 0 1px var(--ui-line); } .o-tree__dir { color: var(--ink-3); cursor: pointer; } .o-tree__dir .o-tree__name { color: var(--ink-2); } .o-tree__chev { width: 12px; height: 12px; color: var(--ink-4); transition: transform var(--dur-fast) var(--ease); flex-shrink: 0; } .o-tree__dir[aria-expanded=\"false\"] .o-tree__chev { transform: rotate(-90deg); } .o-tree__ico { width: 14px; height: 14px; color: var(--ink-4); flex-shrink: 0; } .o-tree__name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; font-family: var(--font-mono); font-size: var(--fs-meta); } .o-tree__status { width: 14px; text-align: center; font: var(--fw-strong) var(--fs-badge) / 1 var(--font-mono); flex-shrink: 0; } .o-tree__status[data-status=\"A\"], .o-tree__row[data-status=\"A\"] .o-tree__name { color: var(--vcs-added); } .o-tree__status[data-status=\"M\"], .o-tree__row[data-status=\"M\"] .o-tree__name { color: var(--vcs-modified); } .o-tree__status[data-status=\"R\"], .o-tree__row[data-status=\"R\"] .o-tree__name { color: var(--vcs-renamed); } .o-tree__status[data-status=\"D\"] { color: var(--vcs-deleted); } .o-tree__row[data-status=\"D\"] .o-tree__name { color: var(--vcs-deleted); text-decoration: line-through; } .o-tree__status[data-status=\"C\"], .o-tree__status[data-status=\"U\"] { color: var(--vcs-conflicted); } .o-tree__status[data-status=\"?\"], .o-tree__row[data-status=\"?\"] .o-tree__name { color: var(--vcs-untracked); } .o-tree__status[data-status=\"!\"], .o-tree__row[data-status=\"!\"] .o-tree__name { color: var(--vcs-ignored); } .o-tree__row[data-status=\"C\"] .o-tree__name, .o-tree__row[data-status=\"U\"] .o-tree__name { color: var(--vcs-conflicted); } .o-tree__add, .o-tree__del { font: var(--fs-badge) / 1 var(--font-mono); font-variant-numeric: tabular-nums; flex-shrink: 0; } .o-tree__add { color: var(--sem-add); } .o-tree__del { color: var(--sem-del); } .o-tree__empty { padding: var(--sp-4) var(--sp-6); color: var(--ink-3); font-size: var(--fs-meta); } .o-diff { display: flex; flex-direction: column; min-width: 0; background: var(--well); font: var(--fs-code) / var(--lh-code) var(--font-mono); color: var(--ink-2); overflow: auto; } .o-diff:focus-visible { outline: none; box-shadow: inset var(--ui-ring); } .o-diff__file { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-3) var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); font: var(--fs-meta) / 1.4 var(--font-mono); color: var(--ink); } .o-diff__line { display: grid; grid-template-columns: 44px 44px 16px minmax(0, 1fr); min-width: max-content; white-space: pre; } .o-diff--split .o-diff__line { grid-template-columns: 44px 16px minmax(0, 1fr) 44px 16px minmax(0, 1fr); } .o-diff--nonum .o-diff__line { grid-template-columns: 16px minmax(0, 1fr); } .o-diff__num { padding: 0 var(--sp-3); text-align: right; color: var(--ink-4); user-select: none; font-variant-numeric: tabular-nums; } .o-diff__sign { text-align: center; color: var(--ink-4); user-select: none; } .o-diff__text { padding-right: var(--sp-7); min-width: 0; } .o-diff__line--add { background: var(--code-add-bg); } .o-diff__line--add .o-diff__text, .o-diff__line--add .o-diff__sign { color: var(--code-add-ink); } .o-diff__line--del { background: var(--code-del-bg); } .o-diff__line--del .o-diff__text, .o-diff__line--del .o-diff__sign { color: var(--code-del-ink); } .o-diff__line--ctx .o-diff__text { color: var(--ink-2); } .o-diff--syn .o-diff__line--add .o-diff__text, .o-diff--syn .o-diff__line--del .o-diff__text, .o-diff--syn .o-diff__line--ctx .o-diff__text { color: var(--ink); } .o-diff--syn .o-diff__cell--add.o-diff__text, .o-diff--syn .o-diff__cell--del.o-diff__text { color: var(--ink); } .o-diff__line--hunk { background: color-mix(in oklch, var(--sem-change), transparent 92%); color: var(--ink-3); } .o-diff__line--hunk .o-diff__text { color: var(--ink-3); font-style: italic; } .o-diff__cell--add { background: var(--code-add-bg); color: var(--code-add-ink); } .o-diff__cell--del { background: var(--code-del-bg); color: var(--code-del-ink); } .o-diff__cell--empty { background: repeating-linear-gradient(135deg, transparent 0 4px, var(--side-a) 4px 8px); } .o-diff__line[data-current=\"1\"], .o-diff__line[data-current=\"true\"] { box-shadow: inset 2px 0 0 var(--ui-ind); background-image: linear-gradient(var(--ui-sel), var(--ui-sel)); } .o-diff__line--add[data-current], .o-diff__line--del[data-current] { background-image: none; } .o-diff__line:hover .o-diff__num { color: var(--ink-2); } .o-diff__comment { margin: var(--sp-3) var(--sp-6) var(--sp-3) 104px; padding: var(--sp-5) var(--sp-6); background: var(--panel); border: 1px solid var(--hair-2); border-radius: var(--r-md); font: var(--fs-body) / 1.5 var(--font-ui); color: var(--ink); white-space: normal; display: flex; flex-direction: column; gap: var(--sp-4); } .o-diff__comment .o-textarea { min-height: 56px; } .o-diff__fold { padding: var(--sp-1) var(--sp-6); color: var(--ink-4); font-size: var(--fs-badge); background: var(--side-a); cursor: pointer; border: 0; text-align: left; } .o-diff__fold:hover { color: var(--ink); } .o-code { display: block; background: var(--well); border: 1px solid var(--hair); border-radius: var(--r-md); font: var(--fs-code) / var(--lh-code) var(--font-mono); color: var(--ink); overflow: auto; padding: var(--sp-4) 0; white-space: pre; } .o-code--flat { border: 0; border-radius: 0; background: var(--panel-2); } .o-code__line { display: flex; min-width: max-content; padding-right: var(--sp-7); } .o-code__num { width: 44px; padding-right: var(--sp-5); text-align: right; color: var(--ink-4); user-select: none; flex-shrink: 0; font-variant-numeric: tabular-nums; } .o-code__line[data-current=\"1\"] { background: var(--ui-sel); } .o-code pre, .o-code code { margin: 0; padding: 0 var(--sp-6); background: none; border: 0; font: inherit; color: inherit; } .tk-kw { color: var(--syn-kw); } .tk-str { color: var(--syn-str); } .tk-num { color: var(--syn-num); } .tk-com { color: var(--syn-com); font-style: italic; } .tk-fn { color: var(--syn-fn); } .tk-type { color: var(--syn-type); } .tk-punc { color: var(--syn-punc); } .o-term { display: flex; flex-direction: column; background: var(--term-bg); color: var(--term-body); font: var(--fs-code) / var(--lh-code) var(--font-mono); padding: var(--sp-5) var(--sp-6); overflow: auto; border-radius: var(--r-md); border: 1px solid var(--hair); white-space: pre-wrap; word-break: break-word; } .o-term--flat { border: 0; border-radius: 0; } .o-term__line { min-height: var(--lh-code); } .o-term__line--err { color: var(--log-err); } .o-term__line--warn { color: var(--log-warn); } .o-term__line--sys { color: var(--log-sys); } .o-term__line--ok { color: var(--sem-add); } .o-term__prompt { color: var(--ui-ink); user-select: none; margin-right: 1ch; } .o-term__input { display: flex; align-items: center; } .o-term__input input { flex: 1; min-width: 0; background: transparent; border: 0; outline: none; color: var(--ink); font: inherit; padding: 0; } .o-term__cursor { display: inline-block; width: 0.6em; height: 1.1em; vertical-align: text-bottom; background: var(--ink); animation: o-blink 1s steps(1) infinite; } .o-composer { display: flex; flex-direction: column; gap: var(--sp-4); padding: var(--sp-5); background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-lg); transition: border-color var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); } .o-composer:focus-within { border-color: var(--ui-focus); box-shadow: var(--ui-ring); } .o-composer .o-textarea, .o-composer__input { min-height: 44px; max-height: 240px; padding: 0 var(--sp-2); background: transparent; border: 0; box-shadow: none; resize: none; font-size: var(--fs-body); color: var(--ink); outline: none; width: 100%; font-family: var(--font-ui); line-height: 1.5; } .o-composer .o-textarea:focus { box-shadow: none; } .o-composer__bar { display: flex; align-items: center; gap: var(--sp-3); } .o-composer__bar > .o-composer__spacer { flex: 1; } .o-composer[aria-busy=\"true\"] { border-color: var(--live-line); } .o-msg { display: flex; flex-direction: column; gap: var(--sp-3); min-width: 0; max-width: 760px; font-size: var(--fs-body); line-height: 1.55; color: var(--ink); } .o-msg__head { display: flex; align-items: center; gap: var(--sp-4); font-size: var(--fs-meta); color: var(--ink-3); } .o-msg__author { color: var(--ink); font-weight: var(--fw-medium); } .o-msg__time { margin-left: auto; color: var(--ink-4); font-variant-numeric: tabular-nums; } .o-msg__body { min-width: 0; overflow-wrap: anywhere; } .o-msg__body p + p { margin-top: var(--sp-4); } .o-msg--user { align-self: flex-end; max-width: 620px; } .o-msg--user .o-msg__body { padding: var(--sp-5) var(--sp-6); background: var(--panel-3); border: 1px solid var(--hair); border-radius: var(--r-lg) var(--r-lg) var(--r-sm) var(--r-lg); } .o-msg--user .o-msg__head { justify-content: flex-end; } .o-msg--agent .o-msg__body { padding: 0 var(--sp-1); } .o-msg--tool { color: var(--ink-2); font-size: var(--fs-meta); } .o-msg--tool .o-msg__body { font-family: var(--font-mono); } .o-msg--system { align-self: center; color: var(--ink-3); font-size: var(--fs-meta); text-align: center; } .o-msg--system .o-msg__body { display: inline-flex; align-items: center; gap: var(--sp-3); } .o-tool { --ts: var(--sem-live); display: flex; flex-direction: column; min-width: 0; background: var(--panel); border: 1px solid var(--hair); border-radius: var(--r-md); overflow: hidden; font-size: var(--fs-meta); } .o-tool[data-state=\"ok\"] { --ts: var(--sem-add); } .o-tool[data-state=\"error\"] { --ts: var(--sem-del); border-color: var(--del-line); } .o-tool__head { display: flex; align-items: center; gap: var(--sp-4); min-height: 32px; padding: 0 var(--sp-6); border: 0; background: transparent; color: var(--ink); font: inherit; text-align: left; cursor: pointer; width: 100%; } .o-tool__head:hover { background: var(--panel-3); } .o-tool__head:focus-visible { outline: none; box-shadow: inset var(--ui-ring); } .o-tool__state { color: var(--ts); display: inline-flex; } .o-tool__name { font-family: var(--font-mono); font-weight: var(--fw-medium); } .o-tool__arg { flex: 1; min-width: 0; color: var(--ink-3); font-family: var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-tool__chev { color: var(--ink-4); transition: transform var(--dur-fast) var(--ease); } .o-tool[data-open] .o-tool__chev, .o-tool[open] .o-tool__chev { transform: rotate(90deg); } .o-tool__body { border-top: 1px solid var(--hair); padding: var(--sp-5) var(--sp-6); background: var(--well); font: var(--fs-code) / var(--lh-code) var(--font-mono); color: var(--ink-2); white-space: pre-wrap; overflow: auto; max-height: 320px; } .o-tool__row { display: flex; gap: var(--sp-4); padding: var(--sp-2) var(--sp-6); font-family: var(--font-mono); color: var(--ink-2); border-top: 1px solid var(--hair); } .o-tool__row > :first-child { color: var(--ink-4); min-width: 64px; } .o-consent { display: flex; flex-direction: column; gap: var(--sp-5); padding: var(--sp-6) var(--sp-7); background: var(--panel); border: 1px solid var(--attn-line); border-radius: var(--r-lg); box-shadow: 0 0 0 3px var(--attn-fill); min-width: 0; } .o-consent__head { display: flex; align-items: center; gap: var(--sp-4); color: var(--ink); font-weight: var(--fw-medium); } .o-consent__head > .o-icon, .o-consent__head > orr-icon { color: var(--sem-attn); } .o-consent__age { margin-left: auto; font-weight: var(--fw-normal); font-size: var(--fs-meta); color: var(--ink-4); font-variant-numeric: tabular-nums; } .o-consent__cmd { padding: var(--sp-5) var(--sp-6); border-radius: var(--r-sm); background: var(--well); border: 1px solid var(--hair); font: 13.5px / 20px var(--font-mono); color: var(--ink); word-break: break-word; white-space: pre-wrap; } .o-consent__rule { font-size: var(--fs-meta); color: var(--ink-3); } .o-consent__rule code { color: var(--ink-2); } .o-consent__actions { display: flex; gap: var(--sp-4); flex-wrap: wrap; align-items: center; } .o-consent__actions .o-kbd { margin-left: var(--sp-2); } .o-turn { display: flex; flex-direction: column; gap: 3px; min-width: 0; } .o-who { display: flex; align-items: center; gap: 7px; min-width: 0; color: var(--ink-3); font: var(--fs-badge) / normal var(--font-ui); } .o-who__you { padding: 1px 5px; border-radius: 3px; background: color-mix(in oklch, var(--accent), transparent 88%); color: var(--accent-ink); font: var(--fs-micro) / normal var(--font-mono); } .o-who__via { color: var(--ink-4); font-family: var(--font-mono); font-variant-numeric: tabular-nums; } .o-who__acts { margin-left: auto; display: flex; align-items: center; gap: 1px; opacity: 0; transition: opacity var(--dur-fast) var(--ease); } .o-turn:hover .o-who__acts, .o-turn:focus-within .o-who__acts { opacity: 1; } .o-who__act { display: grid; place-items: center; flex: none; width: 17px; height: 17px; padding: 3px; border: 0; border-radius: 4px; background: transparent; color: var(--ink-3); cursor: pointer; } .o-who__act:hover { background: var(--panel-3); color: var(--ink); } .o-who__act:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-who__act svg { width: 11px; height: 11px; } .o-bubble { min-width: 0; padding: 8px 11px; border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel); color: var(--ink); line-height: 21.7px; overflow-wrap: anywhere; } .o-bubble--user { background: var(--panel-2); border-color: var(--hair-2); white-space: pre-wrap; } .o-turn--user { align-items: flex-end; } .o-turn__line { display: flex; align-items: flex-end; gap: var(--sp-3); max-width: min(80%, 620px); min-width: 0; } .o-turn__main { display: flex; flex-direction: column; align-items: flex-end; gap: 3px; min-width: 0; } .o-turn--user .o-bubble { width: fit-content; max-width: 100%; border-radius: var(--r-md) var(--r-md) var(--r-sm) var(--r-md); } .o-turn--user .o-who { justify-content: flex-end; } .o-turn__avatar { margin-bottom: 18px; } .o-bubble__cursor { margin-left: 1px; color: var(--sem-live); animation: o-blink 1s steps(2) infinite; } .o-working .o-bubble { display: flex; align-items: center; gap: var(--sp-4); } .o-tool__dot { --d: var(--ink-3); width: 6px; height: 6px; flex: none; border-radius: 50%; background: var(--d); box-shadow: 0 0 0 3px color-mix(in oklch, var(--d), transparent 78%); } .o-tool__dot[data-state=\"running\"] { --d: var(--sem-live); animation: o-pulse 1.4s ease-in-out infinite; } .o-tool__dot[data-state=\"error\"] { --d: var(--sem-del); } .o-tool--row[data-open] .o-tool__chev { transform: rotate(180deg); } .o-edits { min-width: 0; border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel); overflow: hidden; } .o-edits__head { display: flex; align-items: center; gap: 9px; width: 100%; height: 31px; padding: 7px 10px; border: 0; background: transparent; color: var(--ink-2); font: var(--fs-meta) / normal var(--font-ui); letter-spacing: normal; text-align: left; cursor: pointer; } .o-edits__head:hover .o-edits__open { color: var(--accent-ink); } .o-edits__head:focus-visible { outline: none; box-shadow: inset var(--ui-ring); } .o-edits__head > svg { width: 15px; height: 15px; flex: none; color: var(--accent-ink); } .o-edits__title { color: var(--ink); white-space: nowrap; } .o-edits__stat { color: var(--ink-4); font-family: var(--font-mono); font-variant-numeric: tabular-nums; white-space: nowrap; } .o-edits__open { margin-left: auto; color: var(--ink-4); font-size: var(--fs-badge); white-space: nowrap; } .o-edits__chips { display: flex; flex-wrap: wrap; gap: var(--sp-2); padding: 0 10px 9px; } .o-filechip { display: inline-flex; align-items: center; gap: var(--sp-3); height: 22px; padding: 2px 7px; border: 1px solid var(--hair); border-radius: 4px; background: var(--panel-2); color: var(--ink-2); font: var(--fs-badge) / normal var(--font-mono); letter-spacing: normal; white-space: nowrap; cursor: pointer; } .o-filechip:hover { border-color: var(--hair-2); color: var(--ink); } .o-filechip:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-filechip__stat { color: var(--ink-4); font-variant-numeric: tabular-nums; } .o-filechip--more { border-style: dashed; } .o-consent--flat { gap: 7px; padding: 9px var(--sp-6); border-color: var(--hair-2); border-radius: var(--r-md); box-shadow: none; } .o-consent--flat .o-consent__head { gap: var(--sp-4); color: var(--ink-2); font-size: var(--fs-meta); font-weight: var(--fw-normal); } .o-consent--flat .o-consent__head > svg { width: 15px; height: 15px; flex: none; color: var(--sem-attn); } .o-consent--flat .o-consent__cmd { padding: var(--sp-3) 9px; background: var(--bg); color: var(--ink-2); font: var(--fs-meta) / normal var(--font-mono); word-break: break-all; } .o-consent--flat .o-consent__actions { gap: var(--sp-3); } .o-composer__chip { display: inline-flex; align-items: center; gap: 5px; flex: none; min-width: 0; height: 22px; padding: 0 7px; border: 1px solid var(--hair); border-radius: var(--r-sm); background: transparent; color: var(--ink-2); font: var(--fs-badge) / normal var(--font-ui); letter-spacing: normal; white-space: nowrap; overflow: hidden; } button.o-composer__chip { cursor: pointer; } button.o-composer__chip:hover { border-color: var(--hair-2); color: var(--ink); } button.o-composer__chip:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-composer__chip > svg { width: 11px; height: 11px; flex: none; } .o-composer__chip > svg.o-composer__chev { width: 10px; height: 10px; color: var(--ink-4); } .o-composer__meta { display: inline-flex; align-items: center; gap: 4px; flex: none; min-width: 0; padding: 2px 6px; border: 1px solid var(--hair); border-radius: 4px; color: var(--ink-3); font: var(--fs-micro) / var(--fs-micro) var(--font-mono); font-variant-numeric: tabular-nums; white-space: nowrap; overflow: hidden; } .o-composer__meta > i { margin: 0 1px; color: var(--ink-4); font-style: normal; } .o-composer__spacer { flex: 1 1 0; min-width: 4px; } .o-composer__attach { display: flex; align-items: center; justify-content: center; flex: none; width: 21px; height: 21px; padding: 3px; border: 0; border-radius: 4px; background: transparent; color: var(--ink-3); cursor: pointer; } .o-composer__attach:hover { color: var(--ink); background: var(--panel-3); } .o-composer__attach:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-composer__attach > svg { width: 15px; height: 15px; } .o-attachments { display: flex; flex-wrap: wrap; gap: var(--sp-2); } .o-attachments--sent { justify-content: flex-end; } .o-attachments--sent .o-filechip { cursor: default; } .o-filechip__x { display: grid; place-items: center; width: 14px; height: 14px; margin: 0 -3px 0 0; padding: 0; border: 0; border-radius: 3px; background: transparent; color: var(--ink-4); font: 12px / 1 var(--font-ui); cursor: pointer; } .o-filechip__x:hover { color: var(--ink); background: var(--panel-3); } .o-filechip__x:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-attach-error { color: var(--sem-del); font-size: var(--fs-meta); } .o-workbar { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-3) var(--sp-6); border-top: 1px solid var(--hair); background: var(--panel-2); color: var(--ink-3); font-size: var(--fs-meta); } .o-workbar__queued { padding: 2px var(--sp-4); border: 1px solid var(--hair); border-radius: var(--r-pill); background: var(--panel); color: var(--ink-2); font: var(--fs-badge) / normal var(--font-mono); white-space: nowrap; } .o-composer__foot { display: flex; gap: var(--sp-5); padding: 0 var(--sp-2); color: var(--ink-4); font: 11.5px / normal var(--font-mono); white-space: nowrap; overflow: hidden; } .o-composer__foot > .o-composer__also { margin-left: auto; overflow: hidden; text-overflow: ellipsis; } .o-status { display: flex; align-items: center; gap: var(--sp-6); height: var(--statusbar-h); padding: 0 var(--sp-6); background: var(--panel); border-top: 1px solid var(--hair); color: var(--ink-3); font: var(--fs-badge) / 1 var(--font-ui); white-space: nowrap; overflow: hidden; min-width: 0; } .o-status__item { display: inline-flex; align-items: center; gap: var(--sp-3); } .o-status__spacer { flex: 1; } .o-status button { background: none; border: 0; padding: 0 var(--sp-2); height: 100%; color: inherit; font: inherit; cursor: pointer; display: inline-flex; align-items: center; gap: var(--sp-3); } .o-status button:hover { color: var(--ink); background: var(--panel-3); } .o-palette { display: flex; flex-direction: column; width: 620px; max-width: calc(100% - 32px); max-height: 460px; background: var(--panel); border: 1px solid var(--hair-2); border-radius: var(--r-lg); box-shadow: var(--shadow); color: var(--ink); overflow: hidden; animation: o-rise var(--dur-enter) var(--ease); } .o-scrim--palette { place-items: start center; padding-top: 90px; z-index: var(--z-palette); } .o-palette__input { display: flex; align-items: center; gap: var(--sp-5); padding: var(--sp-5) 14px; border-bottom: 1px solid var(--hair); color: var(--ink-3); } .o-palette__input input { flex: 1; min-width: 0; height: 30px; border: 0; outline: none; background: transparent; color: var(--ink); font: var(--fs-phone) var(--font-ui); } .o-palette__input input::placeholder { color: var(--ink-4); } .o-palette__list { flex: 1; min-height: 0; overflow: auto; padding: var(--sp-3) 0; } .o-palette__item { display: flex; align-items: center; gap: var(--sp-5); width: 100%; padding: 7px 14px; border: 0; border-left: 2px solid transparent; background: transparent; color: var(--ink); font: var(--fs-body) var(--font-ui); text-align: left; cursor: pointer; } .o-palette__item > .o-icon, .o-palette__item > orr-icon { color: var(--ink-3); } .o-palette__item[data-active], .o-palette__item:hover { background: var(--panel-3); border-left-color: var(--accent); } .o-palette__group { width: 70px; font-size: var(--fs-badge); color: var(--ink-4); flex-shrink: 0; } .o-palette__label { font-weight: var(--fw-medium); } .o-palette__sub { margin-left: auto; font-size: var(--fs-badge); color: var(--ink-4); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-palette__empty { padding: 14px; color: var(--ink-3); font-size: var(--fs-meta); } .o-palette__foot { display: flex; gap: 14px; padding: var(--sp-4) 14px; border-top: 1px solid var(--hair); font-size: var(--fs-badge); color: var(--ink-4); } .o-table { width: 100%; border-collapse: collapse; font-size: var(--fs-meta); line-height: 1.45; color: var(--ink-2); border-top: 1px solid var(--hair); border-bottom: 1px solid var(--hair); } .o-table th { padding: var(--sp-3) var(--sp-6); text-align: left; vertical-align: bottom; font-weight: var(--fw-medium); color: var(--ink-3); border-bottom: 1px solid var(--hair-2); white-space: nowrap; } .o-table td { padding: var(--sp-3) var(--sp-6); text-align: left; vertical-align: top; border-top: 1px solid var(--hair); } .o-table tr:first-child td { border-top: 0; } .o-table--flush { border-top: 0; border-bottom: 0; } .o-table--flush th:first-child, .o-table--flush td:first-child { padding-left: 0; } .o-table--flush th:last-child, .o-table--flush td:last-child { padding-right: 0; } .o-table--zebra tbody tr:nth-child(even) td { background: var(--side-a); } .o-table--hover tbody tr:hover td { background: var(--panel-3); color: var(--ink); } .o-table__key { font-family: var(--font-mono); color: var(--ink); width: 160px; white-space: nowrap; } .o-table__num { text-align: right; font-variant-numeric: tabular-nums; font-family: var(--font-mono); } .o-table__muted { color: var(--ink-3); } .o-changes { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--panel); color: var(--ink); font: var(--fs-body) / 1.35 var(--font-ui); } .o-changes__head { display: flex; flex-wrap: nowrap; align-items: center; gap: var(--sp-2) var(--sp-4); padding: var(--sp-3) var(--sp-3) var(--sp-3) var(--sp-5); border-bottom: 1px solid var(--hair); flex: none; min-width: 0; } .o-changes__title { flex: 0 1 auto; min-width: 0; font-size: var(--fs-badge); text-transform: uppercase; letter-spacing: 0.12em; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-changes__list { flex: 1; min-height: 0; overflow: auto; padding: var(--sp-2) 0; outline: none; } .o-changes__list:focus-visible { box-shadow: inset var(--ui-ring); } .o-changes__empty { padding: var(--sp-5) var(--sp-6); color: var(--ink-4); } .o-changes__row { display: flex; align-items: center; gap: var(--sp-3); height: var(--row-h); margin: 1px var(--sp-3); padding: 0 var(--sp-5); border-radius: var(--r-sm); cursor: pointer; min-width: 0; } .o-changes__row--dir { padding: 0 var(--sp-4); } .o-changes__row:hover { background: var(--panel-2); } .o-changes__row[aria-selected=\"true\"], .o-changes__row[aria-selected=\"true\"]:hover { background: var(--panel-3); } .o-changes__list:focus-visible .o-changes__row[data-focus] { box-shadow: inset 0 0 0 1px var(--ui-line); } .o-changes__ico { color: var(--ink-4); width: 14px; height: 14px; flex: none; } .o-changes__name { flex: 0 1 auto; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-changes__dir { flex: 1 1 auto; min-width: 0; font-size: var(--fs-meta); color: var(--ink-4); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-changes__dir--from { color: var(--vcs-renamed); } .o-changes__dname { flex: 0 1 auto; min-width: 0; font-size: var(--fs-sm); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-changes__row--gone .o-changes__dname { color: var(--ink-4); text-decoration: line-through; opacity: 0.7; } .o-changes__counts { flex: none; margin-left: auto; } .o-changes__row--dir .o-changes__counts { opacity: 0.75; } .o-state--none { background: transparent; } .o-changes__row--clean .o-changes__name { color: var(--ink-2); } .o-addel { display: inline-flex; gap: var(--sp-2); font-size: var(--fs-meta); font-variant-numeric: tabular-nums; flex: none; } .o-addel__add { color: var(--code-add-ink); } .o-addel__del { color: var(--code-del-ink); } .o-state { --s: var(--vcs-modified); display: inline-grid; place-items: center; width: var(--sp-6); height: var(--sp-6); flex: none; border-radius: 3px; background: color-mix(in oklch, var(--s), transparent 88%); color: var(--s); font: var(--fw-strong) var(--fs-2xs) / 1 var(--font-ui); } .o-state[data-state=\"A\"] { --s: var(--vcs-added); } .o-state[data-state=\"R\"] { --s: var(--vcs-renamed); } .o-state[data-state=\"D\"] { --s: var(--vcs-deleted); background: transparent; } .o-state[data-state=\"C\"], .o-state[data-state=\"U\"] { --s: var(--vcs-conflicted); } .o-state[data-state=\"?\"] { --s: var(--vcs-untracked); } .o-state[data-state=\"!\"] { --s: var(--vcs-ignored); background: transparent; } .o-seg--xs { padding: 2px; gap: 1px; } .o-seg--xs { --seg-px: var(--sp-3); } .o-seg--xs .o-seg__opt { gap: var(--sp-3); } .o-seg__opt[aria-selected=\"true\"] svg, .o-seg__opt[aria-checked=\"true\"] svg { color: var(--ui-ink); } .o-tabbar { display: grid; grid-template-columns: repeat(var(--n, 3), minmax(0, 1fr)); padding: var(--sp-2) 0 var(--sp-8); background: var(--panel); border-top: 1px solid var(--hair); } .o-tabbar__item { position: relative; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; min-height: var(--tap); padding: var(--sp-2) var(--sp-2); border: 0; background: transparent; color: var(--ink-3); font: var(--fw-normal) var(--fs-tag) / 1.2 var(--font-ui); letter-spacing: normal; cursor: pointer; -webkit-tap-highlight-color: transparent; } .o-tabbar__item:hover { color: var(--ink-2); } .o-tabbar__item[aria-selected=\"true\"] { color: var(--ink); font-weight: var(--fw-medium); } .o-tabbar__item[aria-selected=\"true\"]::before { content: \"\"; position: absolute; top: calc(-1 * var(--sp-2) - 1px); left: 50%; width: 24px; height: 2px; margin-left: -12px; border-radius: 0 0 2px 2px; background: var(--ui-ind); } .o-tabbar__item[aria-selected=\"true\"] .o-tabbar__ico { color: var(--ui-ink); } .o-tabbar__item:focus-visible { outline: none; box-shadow: inset var(--ui-ring); border-radius: var(--r-md); } .o-tabbar__item:disabled { opacity: 0.45; cursor: not-allowed; } .o-tabbar__ico { position: relative; display: inline-flex; width: 20px; height: 20px; } .o-tabbar__ico svg { width: 20px; height: 20px; } .o-tabbar__label { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; } .o-tabbar__badge { position: absolute; top: -4px; right: -8px; min-width: 16px; height: 16px; padding: 0 4px; border-radius: var(--r-pill); background: var(--sem-attn); color: var(--on-solid); font: var(--fw-strong) 10px / 16px var(--font-ui); text-align: center; } .o-btn-group { --btn-r: 0; display: inline-flex; align-items: stretch; background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); overflow: hidden; flex-shrink: 0; } .o-btn-group > .o-btn { border: 0; border-radius: 0; height: var(--ctl-h); } .o-btn-group { gap: 1px; } .o-btn-group > * + * { box-shadow: -1px 0 0 var(--hair); } .o-btn-group .o-btn--ghost:hover { --b-bg: var(--panel-3); } .o-btn-group--sm { height: calc(var(--ctl-h-sm) + 4px); align-items: center; } .o-btn-group--sm > .o-btn { height: var(--ctl-h-sm); } .o-btn--caption, .o-btn--caption-close { --b-bg: transparent; --b-fg: var(--ink-3); --b-bd: transparent; width: 36px; height: 43px; padding: 0; border: 0; border-radius: 0; } .o-btn--caption:hover, .o-btn--caption-close:hover { --b-bg: var(--panel-3); --b-fg: var(--ink); } .o-btn--caption-close:hover { --b-bg: var(--sem-del); --b-fg: var(--on-solid); } .o-tool--row { background: transparent; border: 0; border-radius: 0; overflow: visible; } .o-tool--row .o-tool__head { min-height: 19px; height: 19px; padding: 1px 0; gap: 7px; font: var(--fs-meta) / normal var(--font-ui); letter-spacing: normal; color: var(--ink-3); } .o-tool--row .o-tool__head:hover { background: transparent; color: var(--ink); } .o-tool--row .o-tool__name { font-family: var(--font-ui); font-weight: var(--fw-normal); color: var(--ink-2); } .o-tool--row .o-tool__arg { flex: 0 1 auto; min-width: 0; padding: 0; border: 0; border-radius: 0; background: transparent; font: var(--fs-badge) / normal var(--font-mono); color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-tool__meta { flex: none; color: var(--ink-4); font-family: var(--font-mono); font-variant-numeric: tabular-nums; } .o-tool--row .o-tool__chev { width: 11px; height: 11px; color: var(--ink-4); } .o-tool--row .o-tool__body { margin: var(--sp-2) 0 var(--sp-3) var(--sp-6); border: 1px solid var(--hair); border-radius: var(--r-sm); } .o-split-btn { display: inline-flex; align-items: stretch; height: var(--ctl-h); border: 1px solid var(--hair-2); border-radius: var(--r-sm); overflow: hidden; flex-shrink: 0; } .o-split-btn > .o-btn { --btn-r: 0; height: 100%; border: 0; border-radius: 0; } .o-split-btn > * + *, .o-split-btn > .o-btn + .o-btn { border-left: 1px solid var(--hair-2); } .o-split-btn--primary { border-color: transparent; } .o-split-btn--primary > * + *, .o-split-btn--primary > .o-btn + .o-btn { border-left-color: color-mix(in oklch, var(--ui-on-fill), transparent 75%); } .o-split-btn__chip { display: inline-flex; align-items: center; height: 18px; padding: 0 var(--sp-3); border-radius: var(--r-pill); background: var(--panel-3); color: var(--ink-3); font: var(--fw-normal) var(--fs-tag) / 1 var(--font-mono); font-variant-numeric: tabular-nums; } .o-btn--default .o-split-btn__chip, .o-split-btn--primary .o-btn .o-split-btn__chip { background: color-mix(in oklch, var(--ui-on-fill), transparent 85%); color: inherit; } .o-popover { display: flex; flex-direction: column; min-width: 280px; max-width: 420px; background: var(--elev); color: var(--ink); border: 1px solid var(--hair-2); border-radius: var(--r-lg); box-shadow: var(--shadow); font-size: var(--fs-body); overflow: hidden; z-index: var(--z-dropdown); } .o-popover__head { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-5) var(--sp-6); border-bottom: 1px solid var(--hair); } .o-popover__title { flex: 1; min-width: 0; font-weight: var(--fw-medium); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-popover__meta { font-size: var(--fs-meta); color: var(--ink-3); } .o-popover__body { display: flex; flex-direction: column; padding: var(--sp-2); max-height: 360px; overflow: auto; } .o-popover__row { display: flex; align-items: center; gap: var(--sp-4); min-height: var(--row-h); padding: 0 var(--sp-4); border-radius: var(--r-sm); color: var(--ink-2); } .o-popover__row:hover { background: var(--elev-hover); color: var(--ink); } .o-popover__foot { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-4) var(--sp-6); border-top: 1px solid var(--hair); font-size: var(--fs-meta); color: var(--ink-3); } .o-item--bar { position: relative; } .o-item--bar[aria-selected=\"true\"], .o-item--bar[aria-current=\"page\"] { background: var(--panel-3); box-shadow: inset 0 0 0 1px var(--hair-2); color: var(--ink); } .o-item--bar[aria-selected=\"true\"]::before, .o-item--bar[aria-current=\"page\"]::before { content: \"\"; position: absolute; left: 0; top: 6px; bottom: 6px; width: 2.5px; border-radius: 0 2px 2px 0; background: var(--ui-ind); } .o-item--bar[aria-selected=\"true\"] > .o-icon, .o-item--bar[aria-selected=\"true\"] > svg { color: var(--ui-ink); } .o-search-trigger { display: inline-flex; align-items: center; gap: var(--sp-4); height: 26px; padding: 0 var(--sp-3) 0 var(--sp-4); border: 1px solid var(--hair); border-radius: var(--r-sm); background: transparent; color: var(--ink-3); font: var(--fw-normal) var(--fs-meta) / 1 var(--font-ui); letter-spacing: normal; cursor: pointer; flex-shrink: 0; } .o-search-trigger:hover { border-color: var(--hair-2); color: var(--ink-2); background: var(--panel-2); } .o-search-trigger:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-kbd--md > kbd, .o-kbd--md .o-kbd__key { height: 20px; min-width: 20px; padding: 0 var(--sp-3); font-size: var(--fs-xs); font-weight: var(--fw-normal); } .o-kbd--inline, .o-btn .o-kbd, .o-search-trigger .o-kbd, .o-menu__item .o-kbd, .o-palette__item .o-kbd, .o-input-wrap .o-kbd, .o-chip .o-kbd, .o-pill .o-kbd, .o-tab .o-kbd, .o-seg__opt .o-kbd, .o-item .o-kbd { gap: var(--sp-2); margin-left: var(--sp-2); } .o-kbd--inline > kbd, .o-kbd--inline .o-kbd__key, .o-kbd--inline:not(:has(kbd, .o-kbd__key)), .o-btn .o-kbd > kbd, .o-btn .o-kbd__key, .o-btn .o-kbd:not(:has(kbd, .o-kbd__key)), .o-search-trigger .o-kbd > kbd, .o-search-trigger .o-kbd__key, .o-search-trigger .o-kbd:not(:has(kbd, .o-kbd__key)), .o-menu__item .o-kbd > kbd, .o-menu__item .o-kbd__key, .o-palette__item .o-kbd > kbd, .o-palette__item .o-kbd__key, .o-input-wrap .o-kbd > kbd, .o-input-wrap .o-kbd__key, .o-chip .o-kbd__key, .o-pill .o-kbd__key, .o-tab .o-kbd__key, .o-seg__opt .o-kbd__key, .o-item .o-kbd__key { min-width: 0; height: auto; padding: 0; border: 0; border-radius: 0; background: transparent; box-shadow: none; color: var(--ink-3); font: var(--fw-normal) var(--fs-tag) / 1 var(--font-mono); letter-spacing: normal; } .o-btn--default .o-kbd > kbd, .o-btn--default .o-kbd__key, .o-btn:not([class*=\"o-btn--\"]) .o-kbd__key { color: inherit; opacity: 0.7; } .o-choices { display: grid; grid-template-columns: repeat(var(--n, 2), minmax(0, 1fr)); gap: var(--sp-4); min-width: 0; } .o-choices--card { gap: var(--sp-5); } .o-choice { display: flex; align-items: center; gap: 9px; min-width: 0; padding: 9px var(--sp-5); border: 1px solid var(--hair); border-radius: var(--r-md); background: transparent; color: var(--ink); font: var(--fw-normal) var(--fs-meta) / 1.35 var(--font-ui); letter-spacing: normal; text-align: left; cursor: pointer; transition: border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease), box-shadow var(--dur-fast) var(--ease); } .o-choice:hover { border-color: var(--hair-2); } .o-choice[aria-checked=\"true\"] { border-color: var(--accent); background: var(--ui-sel); } .o-choice:focus-visible { outline: none; box-shadow: var(--ui-ring); } .o-choice:disabled, .o-choice[aria-disabled=\"true\"] { opacity: 0.45; cursor: not-allowed; } .o-choice__text { display: flex; flex-direction: column; gap: 2px; min-width: 0; } .o-choice__title { font-weight: var(--fw-medium); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-choice__sub { font-size: var(--fs-badge); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .o-choice--card { flex-direction: column; align-items: stretch; gap: var(--sp-3); padding: var(--sp-6); background: var(--panel-2); font-size: var(--fs-body); } .o-choice--card[aria-checked=\"true\"] { background: var(--panel-2); box-shadow: var(--ui-ring); } .o-choice--card .o-choice__sub { white-space: normal; } .o-scrim--local { position: absolute; } @keyframes o-pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.45; } } @keyframes o-ring { 0% { box-shadow: 0 0 0 0 color-mix(in oklch, currentColor, transparent 55%); } 100% { box-shadow: 0 0 0 6px transparent; } } @keyframes o-blink { 50% { opacity: 0; } } @keyframes o-rise { from { transform: translateY(7px); opacity: 0; } to { transform: none; opacity: 1; } } @keyframes o-sheet-up { from { transform: translateY(100%); } to { transform: none; } } @keyframes o-fade { from { opacity: 0; } to { opacity: 1; } } @keyframes o-spin { to { transform: rotate(360deg); } } @keyframes o-shimmer { 0%, 100% { opacity: 0.55; } 50% { opacity: 0.95; } } @media (prefers-reduced-motion: reduce) { .o-dot--pulse, .o-pill--running::before, .o-skel, .o-term__cursor, .o-dialog, .o-sheet, .o-toast, .o-scrim, .o-palette { animation: none; } } .o-fill-gradient, .o-fill-gradient:hover, .o-fill-gradient:focus-visible { background: linear-gradient(100deg, var(--brand-1), var(--brand-2), var(--brand-3)); color: #0b0b10; } .o-fill-shader, .o-fill-shader:hover, .o-fill-shader:focus-visible { background: url(data:image/jpeg;base64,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) 0 0 / 420px 210px, linear-gradient(100deg, #ff5d9e, #c26cf5, #8b6cf8, #6d6af8, #d9a441, #57c98a, #3fb6c4, #22d3ee, #ff8a5c); background-blend-mode: overlay; color: #0b0b10; position: relative; isolation: isolate; } .o-fill-shader::before { content: \"\"; position: absolute; inset: 0; z-index: -1; border-radius: inherit; background: rgb(255 255 255 / 0.3); pointer-events: none; } .o-band { display: flex; flex-direction: column; min-width: 0; background: var(--panel); border: 1px solid var(--hair); border-bottom: 0; border-radius: var(--r-md) var(--r-md) 0 0; overflow: hidden; } .o-band__row { display: flex; align-items: center; gap: var(--sp-5); min-width: 0; height: 32px; padding: 0 var(--sp-6); font-size: var(--fs-meta); color: var(--ink-2); white-space: nowrap; } .o-band__row + .o-band__row { border-top: 1px solid var(--hair); } .o-band__owner { flex: none; } .o-band__body { flex: 1; min-width: 0; display: flex; align-items: center; gap: var(--sp-4); overflow: hidden; } .o-band__age { flex: none; margin-left: auto; color: var(--ink-4); font-size: var(--fs-badge); font-variant-numeric: tabular-nums; } .o-attached { display: flex; align-items: center; gap: var(--sp-4); min-width: 0; padding: var(--sp-3) var(--sp-6); border-top: 1px dashed var(--hair-2); background: var(--panel-2); color: var(--ink-2); font: var(--fs-meta) / normal var(--font-mono); white-space: nowrap; overflow: hidden; } .o-attached::before { content: \"↳\"; color: var(--ink-4); } .o-attached > .o-badge { font-family: var(--font-ui); } .o-msg > .o-attached { border: 1px dashed var(--hair-2); border-radius: var(--r-sm); }";
  /*@embedded-css-end*/

  const esc = (s) => String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  const emit = (el, name, detail) => el.dispatchEvent(new CustomEvent(name, { detail, bubbles: true, composed: true, cancelable: true }));
  const parseJSON = (s, d) => { if (!s) return d; try { return JSON.parse(s); } catch (e) { console.warn('[orr] bad JSON attribute', e); return d; } };

  /* ── icons: lucide-style stroke set, 24 grid ─────────────────────────── */
  const ICONS = {
    check: '<path d="M20 6 9 17l-5-5"/>',
    x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
    minus: '<path d="M5 12h14"/>',
    'chevron-down': '<path d="m6 9 6 6 6-6"/>',
    'chevron-up': '<path d="m18 15-6-6-6 6"/>',
    'chevron-left': '<path d="m15 18-6-6 6-6"/>',
    'chevron-right': '<path d="m9 18 6-6-6-6"/>',
    search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
    terminal: '<path d="m4 17 6-6-6-6"/><path d="M12 19h8"/>',
    shield: '<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>',
    'git-branch': '<path d="M6 3v12"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>',
    'git-commit': '<circle cx="12" cy="12" r="3"/><path d="M3 12h6"/><path d="M15 12h6"/>',
    'git-pull-request': '<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7"/><path d="M6 9v12"/>',
    file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
    folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    'folder-open': '<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>',
    play: '<path d="M6 3l14 9-14 9z"/>',
    pause: '<rect x="14" y="4" width="4" height="16" rx="1"/><rect x="6" y="4" width="4" height="16" rx="1"/>',
    square: '<rect width="18" height="18" x="3" y="3" rx="2"/>',
    stop: '<rect width="14" height="14" x="5" y="5" rx="2"/>',
    bell: '<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>',
    settings: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
    layers: '<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/>',
    columns: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>',
    message: '<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z"/>',
    send: '<path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/>',
    copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
    external: '<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
    more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
    user: '<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>',
    cloud: '<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z"/>',
    server: '<rect width="20" height="8" x="2" y="2" rx="2"/><rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6 6h.01"/><path d="M6 18h.01"/>',
    relay: '<path d="M4.9 16.1C1 12.2 1 5.8 4.9 1.9"/><path d="M7.8 4.7a6.14 6.14 0 0 0-.8 7.5"/><circle cx="12" cy="9" r="2"/><path d="M16.2 4.8c2 2 2.26 5.11.8 7.47"/><path d="M19.1 1.9a9.96 9.96 0 0 1 0 14.1"/><path d="M9.5 18h5"/><path d="m8 22 4-11 4 11"/>',
    phone: '<rect width="14" height="20" x="5" y="2" rx="2"/><path d="M12 18h.01"/>',
    sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/>',
    moon: '<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>',
    maximize: '<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>',
    minimize: '<path d="M8 3v3a2 2 0 0 1-2 2H3"/><path d="M21 8h-3a2 2 0 0 1-2-2V3"/><path d="M3 16h3a2 2 0 0 1 2 2v3"/><path d="M16 21v-3a2 2 0 0 1 2-2h3"/>',
    'arrow-up': '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
    'arrow-down': '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
    'arrow-left': '<path d="m12 19-7-7 7-7"/><path d="M19 12H5"/>',
    'arrow-right': '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
    alert: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
    info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>',
    'check-circle': '<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>',
    'x-circle': '<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>',
    trash: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
    edit: '<path d="M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
    refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
    clock: '<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>',
    lock: '<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
    eye: '<path d="M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0"/><circle cx="12" cy="12" r="3"/>',
    download: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>',
    upload: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m17 8-5-5-5 5"/><path d="M12 3v12"/>',
    menu: '<path d="M4 6h16"/><path d="M4 12h16"/><path d="M4 18h16"/>',
    filter: '<path d="M22 3H2l8 9.46V19l4 2v-8.54z"/>',
    sparkle: '<path d="M12 3l1.9 5.8L20 11l-6.1 2.2L12 19l-1.9-5.8L4 11l6.1-2.2Z"/>',
    bot: '<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2"/><path d="M20 14h2"/><path d="M15 13v2"/><path d="M9 13v2"/>',
    cpu: '<rect width="16" height="16" x="4" y="4" rx="2"/><rect width="6" height="6" x="9" y="9" rx="1"/><path d="M15 2v2"/><path d="M15 20v2"/><path d="M2 15h2"/><path d="M2 9h2"/><path d="M20 15h2"/><path d="M20 9h2"/><path d="M9 2v2"/><path d="M9 20v2"/>',
    globe: '<circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/>',
    link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    key: '<circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6"/><path d="m15.5 7.5 3 3L22 7l-3-3"/>',
    help: '<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>',
    'panel-left': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>',
    'panel-right': '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/>',
    home: '<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .71-1.53l7-6a2 2 0 0 1 2.58 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    paperclip: '<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>',
    at: '<circle cx="12" cy="12" r="4"/><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>',
    zap: '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
    puzzle: '<path d="M15.39 4.39a1 1 0 0 0 1.68-.47 2.5 2.5 0 1 1 3.01 3.01 1 1 0 0 0-.47 1.68l1.68 1.68a2.4 2.4 0 0 1 0 3.42l-1.61 1.61a1 1 0 0 1-1.68-.47 2.5 2.5 0 1 0-3.01 3.01 1 1 0 0 1 .47 1.68l-1.61 1.61a2.4 2.4 0 0 1-3.42 0l-1.68-1.68a1 1 0 0 0-1.68.47 2.5 2.5 0 1 1-3.01-3.01 1 1 0 0 0 .47-1.68l-1.68-1.68a2.4 2.4 0 0 1 0-3.42l1.61-1.61a1 1 0 0 1 1.68.47 2.5 2.5 0 1 0 3.01-3.01 1 1 0 0 1-.47-1.68l1.61-1.61a2.4 2.4 0 0 1 3.42 0z"/>',
    history: '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>',
    monitor: '<rect width="18" height="11" x="3" y="5" rx="1.5"/><path d="M8 20h8"/><path d="M12 16v4"/>',
    repo: '<path d="M6 3h11a1 1 0 0 1 1 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 0 1 1-1z"/><path d="M9 7h6"/>',
    grip: '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>'
  };
  const ICON_SIZES = { xs: 12, sm: 14, md: 16, lg: 20, xl: 24 };
  function svgIcon(name, size, extra) {
    const body = ICONS[name];
    if (!body && name) console.warn('[orr] unknown icon "' + name + '". Known: ' + Object.keys(ICONS).join(', '));
    const px = ICON_SIZES[size] || (parseFloat(size) || 16);
    return '<svg class="o-icon-svg ' + (extra || '') + '" width="' + px + '" height="' + px + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + (body || ICONS.square) + '</svg>';
  }

  const MARK_D = 'M85.00 50.00 L84.82 48.83 L84.30 47.71 L83.43 46.68 L82.25 45.80 L80.77 45.10 L79.03 44.62 L77.08 44.39 L74.94 44.43 L72.67 44.77 L70.33 45.42 L67.95 46.37 L65.58 47.62 L63.29 49.17 L61.12 50.98 L59.10 53.03 L57.28 55.29 L55.69 57.72 L54.37 60.27 L53.32 62.90 L52.56 65.56 L52.09 68.19 L51.92 70.75 L52.04 73.18 L52.41 75.44 L53.03 77.48 L53.85 79.28 L54.85 80.78 L55.97 81.97 L57.18 82.82 L58.42 83.33 L59.65 83.48 L60.82 83.29 L61.87 82.76 L62.78 81.91 L63.48 80.77 L63.96 79.37 L64.17 77.75 L64.09 75.95 L63.70 74.02 L63.00 72.00 L61.98 69.95 L60.64 67.91 L59.00 65.95 L57.08 64.09 L54.90 62.38 L52.51 60.87 L49.93 59.59 L47.22 58.56 L44.42 57.80 L41.58 57.33 L38.76 57.14 L35.99 57.24 L33.35 57.61 L30.86 58.24 L28.59 59.10 L26.55 60.16 L24.80 61.38 L23.35 62.71 L22.23 64.12 L21.44 65.56 L21.00 66.97 L20.91 68.31 L21.14 69.52 L21.68 70.57 L22.52 71.41 L23.60 72.01 L24.90 72.33 L26.38 72.35 L27.99 72.05 L29.67 71.42 L31.39 70.45 L33.09 69.16 L34.73 67.55 L36.25 65.65 L37.62 63.48 L38.79 61.08 L39.74 58.49 L40.43 55.74 L40.86 52.90 L41.00 50.00 L40.86 47.10 L40.43 44.26 L39.74 41.51 L38.79 38.92 L37.62 36.52 L36.25 34.35 L34.73 32.45 L33.09 30.84 L31.39 29.55 L29.67 28.58 L27.99 27.95 L26.38 27.65 L24.90 27.67 L23.60 27.99 L22.52 28.59 L21.68 29.43 L21.14 30.48 L20.91 31.69 L21.00 33.03 L21.44 34.44 L22.23 35.88 L23.35 37.29 L24.80 38.62 L26.55 39.84 L28.59 40.90 L30.86 41.76 L33.35 42.39 L35.99 42.76 L38.76 42.86 L41.58 42.67 L44.42 42.20 L47.22 41.44 L49.93 40.41 L52.51 39.13 L54.90 37.62 L57.08 35.91 L59.00 34.05 L60.64 32.09 L61.98 30.05 L63.00 28.00 L63.70 25.98 L64.09 24.05 L64.17 22.25 L63.96 20.63 L63.48 19.23 L62.78 18.09 L61.87 17.24 L60.82 16.71 L59.65 16.52 L58.42 16.67 L57.18 17.18 L55.97 18.03 L54.85 19.22 L53.85 20.72 L53.03 22.52 L52.41 24.56 L52.04 26.82 L51.92 29.25 L52.09 31.81 L52.56 34.44 L53.32 37.10 L54.37 39.73 L55.69 42.28 L57.28 44.71 L59.10 46.97 L61.12 49.02 L63.29 50.83 L65.58 52.38 L67.95 53.63 L70.33 54.58 L72.67 55.23 L74.94 55.57 L77.08 55.61 L79.03 55.38 L80.77 54.90 L82.25 54.20 L83.43 53.32 L84.30 52.29 L84.82 51.17 L85.00 50.00 Z';
  let markSeq = 0;
  function markSvg(px, plate) {
    const id = 'om' + (++markSeq);
    return '<svg width="' + px + '" height="' + px + '" viewBox="0 0 100 100" fill="none" role="img" aria-label="Orrery">' +
      (plate ? '<rect width="100" height="100" rx="22" fill="var(--brand-plate)"/>' : '') +
      '<defs><linearGradient id="' + id + 'r" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="var(--brand-1)"/><stop offset="0.5" stop-color="var(--brand-2)"/><stop offset="1" stop-color="var(--brand-3)"/></linearGradient>' +
      '<radialGradient id="' + id + 'c" cx="50%" cy="50%"><stop offset="0" stop-color="var(--brand-core)" stop-opacity="0.95"/><stop offset="0.4" stop-color="var(--brand-2)"/><stop offset="1" stop-color="var(--brand-2)" stop-opacity="0.2"/></radialGradient></defs>' +
      '<path d="' + MARK_D + '" fill="none" stroke="url(#' + id + 'r)" stroke-width="4.6" stroke-linejoin="round"/>' +
      '<circle cx="50" cy="50" r="12" fill="url(#' + id + 'c)"/></svg>';
  }


  /* ═══ OrrSyntax ═══ tiny, light highlighter for js/ts/rust/json/toml/css/md. Token kinds: kw str num com fn type punc
     (colours: --syn-*). Public API on window.OrrSyntax:
       tokenize(text, lang) → lines: [[{text, kind}], …]   (kind null = plain; never HTML — safe for templates)
       highlight(text, lang) → HTML string of <span class="tk-…"> (for innerHTML users only)
       lang(fileNameOrExt) → normalized language id ('ts' | 'rust' | 'json' | 'toml' | 'css' | 'md' | null)
       color(kind) → 'var(--syn-…)' for inline styling. */
  const OrrSyntax = (() => {
    const ALIAS = { js: 'ts', jsx: 'ts', mjs: 'ts', cjs: 'ts', ts: 'ts', tsx: 'ts', mts: 'ts', cts: 'ts', javascript: 'ts', typescript: 'ts',
      rs: 'rust', rust: 'rust', json: 'json', jsonc: 'json', json5: 'json', toml: 'toml', css: 'css', scss: 'css', less: 'css',
      md: 'md', markdown: 'md', mdx: 'md' };
    const lang = (s) => { if (!s) return null; const e = String(s).toLowerCase().split('/').pop().split('.').pop(); return ALIAS[e] || null; };
    const words = (s) => '\\b(?:' + s.trim().split(/\s+/).join('|') + ')\\b';
    const TS_KW = words('break case catch class const continue debugger default delete do else enum export extends false finally for from function get if implements import in instanceof interface let new null of package private protected public readonly return set static super switch this throw true try type typeof undefined var void while with yield async await as declare namespace abstract keyof satisfies');
    const TS_TYPE = words('string number boolean any unknown never object symbol bigint void Promise Array Record Map Set Partial Readonly Error');
    const RS_KW = words('as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while');
    const RS_TYPE = words('i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str String Vec Option Result Box Rc Arc HashMap HashSet');
    const NUM = '\\b(?:0x[0-9a-fA-F_]+|\\d[\\d_]*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)(?:[a-z]\\w*)?\\b';
    const RULES = {
      ts: [['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'], ['str', '`(?:\\\\[\\s\\S]|[^`\\\\])*`|"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''],
        ['kw', TS_KW], ['type', TS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'], ['num', NUM], ['fn', '\\b[A-Za-z_$][\\w$]*(?=\\s*\\()'], ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~@]']],
      rust: [['com', '//[^\\n]*|/\\*[\\s\\S]*?\\*/'], ['str', 'r#*"[\\s\\S]*?"#*|b?"(?:\\\\.|[^"\\\\])*"|b?\'(?:\\\\.|[^\'\\\\])\''],
        ['kw', RS_KW + "|'[a-z_]\\w*"], ['type', RS_TYPE + '|\\b[A-Z][A-Za-z0-9_]*\\b'], ['num', NUM], ['fn', '\\b[a-z_]\\w*!?(?=\\s*[(!])'], ['punc', '[{}()\\[\\];,.:<>=+\\-*/%!&|?^~#@]']],
      json: [['com', '//[^\\n]*'], ['type', '"(?:\\\\.|[^"\\\\])*"(?=\\s*:)'], ['str', '"(?:\\\\.|[^"\\\\])*"'], ['kw', words('true false null')], ['num', '-?' + NUM], ['punc', '[{}\\[\\],:]']],
      toml: [['com', '#[^\\n]*'], ['type', '^\\s*\\[\\[?[^\\]\\n]*\\]\\]?'], ['str', '"""[\\s\\S]*?"""|\'\'\'[\\s\\S]*?\'\'\'|"(?:\\\\.|[^"\\\\\\n])*"|\'[^\'\\n]*\''],
        ['kw', words('true false')], ['fn', '^\\s*[A-Za-z0-9_.\\-"]+(?=\\s*=)'], ['num', '\\d{4}-\\d{2}-\\d{2}(?:[T ][\\d:.]+Z?)?|[+-]?' + NUM], ['punc', '[=\\[\\],{}.]']],
      css: [['com', '/\\*[\\s\\S]*?\\*/'], ['str', '"(?:\\\\.|[^"\\\\\\n])*"|\'(?:\\\\.|[^\'\\\\\\n])*\''], ['kw', '@[\\w-]+|!important'],
        ['fn', '[\\w-]+(?=\\()'], ['type', '--[\\w-]+|[\\w-]+(?=\\s*:(?![^{]*\\{))'], ['num', '#[0-9a-fA-F]{3,8}\\b|-?\\d*\\.?\\d+(?:%|[a-z]+)?'], ['punc', '[{}();:,>+~*]']],
      md: [['com', '<!--[\\s\\S]*?-->'], ['kw', '^#{1,6} [^\\n]*'], ['str', '```[\\s\\S]*?```|`[^`\\n]+`'], ['type', '\\*\\*[^*\\n]+\\*\\*|__[^_\\n]+__'],
        ['fn', '\\[[^\\]\\n]+\\]\\([^)\\n]+\\)'], ['punc', '^\\s*(?:[-*+]|\\d+\\.)\\s|^>\\s?']]
    };
    const RX = {};
    const compile = (l) => RX[l] || (RX[l] = { re: new RegExp(RULES[l].map(([, r]) => '(' + r + ')').join('|'), 'gm'), kinds: RULES[l].map(([k]) => k) });
    function flat(text, l) {
      const src = String(text == null ? '' : text);
      const id = ALIAS[l] || (RULES[l] ? l : lang(l));
      if (!id) return [{ text: src, kind: null }];
      const { re, kinds } = compile(id);
      const out = []; let last = 0, m;
      re.lastIndex = 0;
      while ((m = re.exec(src))) {
        if (m[0] === '') { re.lastIndex++; continue; }
        if (m.index > last) out.push({ text: src.slice(last, m.index), kind: null });
        let k = null; for (let i = 1; i < m.length; i++) if (m[i] !== undefined) { k = kinds[i - 1]; break; }
        out.push({ text: m[0], kind: k });
        last = m.index + m[0].length;
      }
      if (last < src.length) out.push({ text: src.slice(last), kind: null });
      return out;
    }
    function tokenize(text, l) {
      const lines = [[]];
      flat(text, l).forEach((t) => {
        const parts = t.text.split('\n');
        parts.forEach((p, i) => { if (i) lines.push([]); if (p) lines[lines.length - 1].push({ text: p, kind: t.kind }); });
      });
      return lines;
    }
    const e = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    const lineHtml = (toks) => toks.map((t) => t.kind ? '<span class="tk-' + t.kind + '">' + e(t.text) + '</span>' : e(t.text)).join('');
    function highlight(text, l) { return tokenize(text, l).map(lineHtml).join('\n'); }
    const color = (k) => k ? 'var(--syn-' + k + ')' : 'inherit';
    return { tokenize, highlight, lang, color, lineHtml, kinds: ['kw', 'str', 'num', 'com', 'fn', 'type', 'punc'] };
  })();
  window.OrrSyntax = OrrSyntax;

  /* ── base element ───────────────────────────────────────────────────── */
  const HOST_CSS = ':host{box-sizing:border-box;-webkit-text-fill-color:currentColor}*{-webkit-text-fill-color:currentColor}:host([hidden]){display:none!important}*,*::before,*::after{box-sizing:border-box}' +
    'button{font:inherit;color:inherit;letter-spacing:inherit;margin:0}button:not([class]){background:none;border:0;padding:0;cursor:pointer}' +
    '.o-icon-svg{display:block;flex-shrink:0}[hidden]{display:none!important}.r{display:contents}';

  // one shared sheet for all shadow roots + one small sheet per element class; <style> fallback where
  // constructed sheets are unsupported
  const CAN_ADOPT = (() => { try { return 'adoptedStyleSheets' in Document.prototype && typeof new CSSStyleSheet().replaceSync === 'function'; } catch (e) { return false; } })();
  let SHARED = null;
  const PER = new Map();
  function sheetFor(text) { const s = new CSSStyleSheet(); s.replaceSync(text); return s; }
  function adopt(root, cls) {
    const own = HOST_CSS + (cls.css || '');
    if (CAN_ADOPT) {
      if (!SHARED) SHARED = sheetFor(COMPONENT_CSS);
      if (!PER.has(cls)) PER.set(cls, sheetFor(own));
      root.adoptedStyleSheets = [SHARED, PER.get(cls)];
      return '';
    }
    return '<style>' + COMPONENT_CSS + own + '</style>';
  }

  class OrrElement extends HTMLElement {
    static get observedAttributes() { return this.attrs || []; }
    constructor() {
      super();
      const root = this.attachShadow({ mode: 'open', delegatesFocus: !!this.constructor.focus });
      root.innerHTML = adopt(root, this.constructor) + '<div class="r"></div>';
      this._r = root.lastChild;
      this._ready = false;
    }
    connectedCallback() {
      this._ready = true;
      this.render();
      if (this.constructor.watchChildren && !this._mo) {
        this._mo = new MutationObserver(() => this.childrenChanged ? this.childrenChanged() : this.render());
        this._mo.observe(this, { childList: true, subtree: true, characterData: true });
      }
      if (this.mounted) this.mounted();
    }
    disconnectedCallback() { if (this._mo) { this._mo.disconnect(); this._mo = null; } if (this.unmounted) this.unmounted(); }
    attributeChangedCallback(name, oldV, newV) {
      if (!this._ready || oldV === newV) return;
      if (this.attrChanged && this.attrChanged(name, newV)) return;
      this.render();
    }
    a(n, d) { const v = this.getAttribute(n); return v == null ? (d === undefined ? '' : d) : v; }
    has(n) { return this.hasAttribute(n); }
    $(sel) { return this.shadowRoot.querySelector(sel); }
    $$(sel) { return Array.from(this.shadowRoot.querySelectorAll(sel)); }
    html(s) { this._r.innerHTML = s; }
    render() {}
  }
  const def = (name, cls) => { if (!customElements.get(name)) customElements.define(name, cls); };

  /* selection inside a group is derived, never written onto the children: the canvas runtime (React) owns
     light-DOM attributes and drops ones it did not set. A child is selected when it has `selected` itself, or when
     its group's `value` equals its `value`; with no value anywhere, `firstDefault` groups select their first child. */
  function groupSelected(child, groupTag, childTag, firstDefault) {
    if (child.hasAttribute('selected')) return true;
    const g = child.parentElement && child.parentElement.closest(groupTag);
    if (!g) return false;
    if (g.hasAttribute('value')) return g.getAttribute('value') === child.getAttribute('value');
    if (!firstDefault) return false;
    const kids = Array.from(g.querySelectorAll(childTag));
    return !kids.some((k) => k.hasAttribute('selected')) && kids[0] === child;
  }
  function refreshKids(group, childTag) {
    group.querySelectorAll(childTag).forEach((k) => { if (k._ready) k.render(); });
  }

  /* shared: roving selection for groups of child elements (tabs, seg, list) */
  function groupKeys(host, childSel, e, horizontal) {
    const items = Array.from(host.querySelectorAll(childSel)).filter((c) => !c.hasAttribute('disabled') && !c.hidden);
    if (!items.length) return;
    const cur = items.findIndex((c) => c === document.activeElement || c.contains(document.activeElement) || c.matches(':focus-within'));
    const next = horizontal ? ['ArrowRight', 'ArrowLeft'] : ['ArrowDown', 'ArrowUp'];
    let i = cur;
    if (e.key === next[0]) i = cur < 0 ? 0 : (cur + 1) % items.length;
    else if (e.key === next[1]) i = cur <= 0 ? items.length - 1 : cur - 1;
    else if (e.key === 'Home') i = 0;
    else if (e.key === 'End') i = items.length - 1;
    else return null;
    e.preventDefault();
    items[i].focus();
    return items[i];
  }

  /* ═══ orr-icon ═══ */
  def('orr-icon', class extends OrrElement {
    static attrs = ['name', 'size', 'label'];
    static css = ':host{display:inline-flex;vertical-align:middle;line-height:0;color:inherit}';
    render() {
      const lab = this.a('label');
      this.html('<span class="o-icon o-icon--' + esc(this.a('size', 'md')) + '"' + (lab ? ' role="img" aria-label="' + esc(lab) + '"' : '') + ' style="width:auto;height:auto;display:inline-flex">' + svgIcon(this.a('name'), this.a('size', 'md')) + '</span>');
    }
  });

  /* ═══ orr-button ═══ */
  def('orr-button', class extends OrrElement {
    static attrs = ['variant', 'size', 'icon', 'icon-end', 'disabled', 'loading', 'pressed', 'type', 'label', 'block'];
    static focus = true;
    static watchChildren = true;
    static css = ':host{display:inline-flex;vertical-align:middle}:host([block]){display:flex}:host([block]) .o-btn{width:100%}';
    childrenChanged() { this.render(); }
    render() {
      const v = this.a('variant', 'default'), s = this.a('size', 'md');
      const text = this.textContent.trim();
      const iconOnly = this.has('icon') && !text;
      const isz = s === 'sm' ? 'sm' : s === 'lg' ? 'lg' : 'sm';
      const cls = ['o-btn', 'o-btn--' + v, s !== 'md' ? 'o-btn--' + s : '', iconOnly ? 'o-btn--icon' : ''].join(' ');
      const busy = this.has('loading');
      const lead = busy ? '<span class="o-spin o-spin--sm"></span>' : (this.has('icon') ? svgIcon(this.a('icon'), isz) : '');
      const trail = this.has('icon-end') ? svgIcon(this.a('icon-end'), isz) : '';
      const lab = this.a('label') || (iconOnly ? this.a('icon') : '');
      this.html('<button part="button" class="' + cls + '" type="button"' + (this.has('disabled') ? ' disabled' : '') + (busy ? ' aria-busy="true"' : '') +
        (this.has('pressed') ? ' aria-pressed="' + (this.a('pressed') !== 'false') + '"' : '') + (lab ? ' aria-label="' + esc(lab) + '"' : '') + '>' + lead + '<slot></slot>' + trail + '</button>');
    }
  });

  /* ═══ orr-button-group ═══ bordered strip of buttons (usually ghost icon buttons), hairline dividers */
  def('orr-button-group', class extends OrrElement {
    static attrs = ['label'];
    static css = ':host{display:inline-flex;vertical-align:middle}::slotted(:not(:first-child)){box-shadow:-1px 0 0 var(--hair)}';
    render() { this.html('<div class="o-btn-group" role="group"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>'); }
  });

  /* ═══ orr-dot ═══ */
  def('orr-dot', class extends OrrElement {
    static attrs = ['state', 'pulse', 'size'];
    static css = ':host{display:inline-flex;vertical-align:middle;align-items:center}';
    render() {
      const st = this.a('state', 'idle');
      this.html('<span class="o-dot o-dot--' + esc(st) + (this.has('pulse') ? ' o-dot--pulse' : '') + (this.a('size') === 'sm' ? ' o-dot--sm' : '') + '" role="img" aria-label="' + esc(st) + '"></span>');
    }
  });

  /* ═══ orr-pill ═══ */
  def('orr-pill', class extends OrrElement {
    static attrs = ['state', 'nodot'];
    static css = ':host{display:inline-flex;vertical-align:middle}';
    render() {
      const st = this.a('state', 'idle');
      this.html('<span class="o-pill o-pill--' + esc(st) + (this.has('nodot') ? ' o-pill--nodot' : '') + '"><slot>' + esc(st) + '</slot></span>');
    }
  });

  /* ═══ orr-chip ═══ */
  def('orr-chip', class extends OrrElement {
    static attrs = ['removable', 'selected', 'icon'];
    static css = ':host{display:inline-flex;vertical-align:middle}';
    render() {
      this.html('<span class="o-chip"' + (this.has('selected') ? ' aria-selected="true"' : '') + '>' + (this.has('icon') ? svgIcon(this.a('icon'), 'xs') : '') + '<slot></slot>' +
        (this.has('removable') ? '<button class="o-chip__x" type="button" aria-label="Remove">' + svgIcon('x', 'xs') + '</button>' : '') + '</span>');
      const x = this.$('.o-chip__x');
      if (x) x.addEventListener('click', (e) => { e.stopPropagation(); emit(this, 'orr-close', { value: this.textContent.trim() }); });
    }
  });

  /* ═══ orr-kbd ═══ "Ctrl K" or "Ctrl+K" → one cap per key */
  def('orr-kbd', class extends OrrElement {
    static attrs = ['size', 'inline'];
    static watchChildren = true;
    static css = ':host{display:inline-flex;vertical-align:middle}';
    render() {
      const keys = this.textContent.trim().split(/\s+|\+(?=.)/).filter(Boolean);
      const inline = this.has('inline') || !!this.closest('button, a, orr-button, orr-menu-item, orr-cmd-item, orr-chip, orr-pill, orr-tab, orr-seg-opt, orr-item, .o-btn, .o-search-trigger, .o-menu__item, .o-palette__item, .o-input-wrap, .o-chip, .o-pill');
      this.html('<span class="o-kbd' + (inline ? ' o-kbd--inline' : this.a('size') === 'md' ? ' o-kbd--md' : '') + '">' + keys.map((k) => '<kbd class="o-kbd__key">' + esc(k) + '</kbd>').join('') + '</span>');
    }
  });

  /* ═══ orr-badge ═══ */
  def('orr-badge', class extends OrrElement {
    static attrs = ['tone', 'solid'];
    static css = ':host{display:inline-flex;vertical-align:middle}';
    render() {
      this.html('<span class="o-badge o-badge--' + esc(this.a('tone', 'neutral')) + (this.has('solid') ? ' o-badge--solid' : '') + '"><slot></slot></span>');
    }
  });

  /* ═══ overlay base: orr-dialog, orr-sheet ═══ */
  class Overlay extends OrrElement {
    static focus = true;
    static css = ':host{display:contents}.o-scrim--local{position:absolute}';
    get local() { return !!(this.has('inline') || this.closest('.o-sheet-host')); }
    close(reason) {
      if (emit(this, 'orr-close', { reason })) this.removeAttribute('open');
    }
    wire() {
      const scrim = this.$('.o-scrim');
      if (!scrim) return;
      scrim.addEventListener('mousedown', (e) => { if (e.target === scrim && !this.has('persistent')) this.close('scrim'); });
      this.$$('[data-close]').forEach((b) => b.addEventListener('click', () => this.close('button')));
      const panel = this.$('[role="dialog"]');
      panel.addEventListener('keydown', (e) => {
        if (e.key === 'Escape' && !this.has('persistent')) { e.stopPropagation(); this.close('escape'); }
        if (e.key === 'Tab') this.trap(e, panel);
      });
      this.$$('slot').forEach((s) => {
        const sync = () => { const box = s.closest('[data-slotbox]'); if (box) box.hidden = !s.assignedNodes({ flatten: true }).some((n) => n.nodeType === 1 || n.textContent.trim()); };
        s.addEventListener('slotchange', sync); sync();
      });
      if (!this.has('nofocus')) requestAnimationFrame(() => { const f = this.focusables(panel)[0]; (f || panel).focus({ preventScroll: true }); });
    }
    focusables(panel) {
      const sel = 'button:not([disabled]),[href],input:not([disabled]),select,textarea,[tabindex]:not([tabindex="-1"]),orr-button:not([disabled]),orr-input,orr-textarea,orr-select,orr-switch,orr-checkbox';
      const inner = Array.from(panel.querySelectorAll('[data-close]'));
      const light = Array.from(this.querySelectorAll(sel)).filter((el) => !el.closest('[hidden]'));
      return light.concat(inner);
    }
    trap(e, panel) {
      const f = this.focusables(panel); if (!f.length) return;
      const act = this.shadowRoot.activeElement || document.activeElement;
      const i = f.findIndex((el) => el === act || el.contains(act));
      if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); }
    }
  }

  def('orr-dialog', class extends Overlay {
    static attrs = ['open', 'heading', 'size', 'sub', 'icon', 'tone', 'inline'];
    render() {
      if (!this.has('open')) { this.html(''); return; }
      const h = this.a('heading');
      const ico = this.has('icon') ? '<span class="o-dialog__ico' + (this.a('tone') === 'danger' ? ' o-dialog__ico--danger' : '') + '">' + svgIcon(this.a('icon'), 'sm') + '</span>' : '';
      this.html('<div class="o-scrim' + (this.local ? ' o-scrim--local' : '') + '" part="scrim"><div class="o-dialog o-dialog--' + esc(this.a('size', 'md')) + '" role="dialog" aria-modal="true" aria-label="' + esc(h) + '" tabindex="-1" part="dialog">' +
        '<div class="o-dialog__head">' + ico + '<slot name="head"><span style="flex:1;min-width:0;display:flex;flex-direction:column"><span class="o-dialog__title">' + esc(h) + '</span>' + (this.has('sub') ? '<span class="o-dialog__sub">' + esc(this.a('sub')) + '</span>' : '') + '</span></slot>' +
        '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm o-dialog__close" type="button" data-close aria-label="Close">' + svgIcon('x', 'sm') + '</button></div>' +
        '<div class="o-dialog__body"><slot></slot></div>' +
        '<div class="o-dialog__foot" data-slotbox><slot name="foot"></slot></div></div></div>');
      this.wire();
    }
  });

  def('orr-sheet', class extends Overlay {
    static attrs = ['open', 'heading', 'inline'];
    render() {
      if (!this.has('open')) { this.html(''); return; }
      const h = this.a('heading');
      this.html('<div class="o-scrim o-scrim--sheet' + (this.local ? ' o-scrim--local' : '') + '" part="scrim"><div class="o-sheet" role="dialog" aria-modal="true" aria-label="' + esc(h) + '" tabindex="-1" part="sheet">' +
        '<div class="o-sheet__head"><slot name="head"><span class="o-sheet__title">' + esc(h) + '</span></slot>' +
        '<button class="o-btn o-btn--ghost o-btn--icon" style="width:var(--tap);height:var(--tap)" type="button" data-close aria-label="Close">' + svgIcon('x', 'md') + '</button></div>' +
        '<div class="o-sheet__body"><slot></slot></div><div class="o-sheet__foot" data-slotbox><slot name="foot"></slot></div></div></div>');
      this.wire();
    }
  });

  /* ═══ selectable groups: orr-tabs/orr-tab, orr-seg/orr-seg-opt ═══ */
  function makeGroup(tag, childTag, wrapCls, role, childRole, selAttr) {
    def(tag, class extends OrrElement {
      static attrs = ['value', 'block', 'size', 'label', 'card', 'columns'];
      static css = ':host{display:block}:host([inline]){display:inline-block}' + (wrapCls === 'o-seg' ? ':host{display:inline-block}:host([block]){display:block}' : '');
      mounted() {
        this.addEventListener('click', (e) => {
          const c = e.target.closest(childTag);
          if (!c || !this.contains(c) || c.hasAttribute('disabled')) return;
          this.select(c.getAttribute('value'), true);
        });
        this.addEventListener('keydown', (e) => {
          const c = groupKeys(this, childTag, e, true);
          if (c && wrapCls === 'o-seg') this.select(c.getAttribute('value'), true);
          if (c && wrapCls === 'o-tabs') this.select(c.getAttribute('value'), true);
        });
        this._mo2 = new MutationObserver(() => this.sync());
        this._mo2.observe(this, { childList: true });
      }
      unmounted() { if (this._mo2) this._mo2.disconnect(); }
      get value() { return this.getAttribute('value'); }
      set value(v) { this.setAttribute('value', v); }
      select(v, user) {
        if (v == null) return;
        const changed = v !== this.getAttribute('value');
        this.setAttribute('value', v);
        if (user && changed) emit(this, 'orr-change', { value: v });
      }
      sync() { refreshKids(this, childTag); }
      render() {
        const s = this.a('size');
        this.html('<div class="' + wrapCls + (this.has('block') ? ' ' + wrapCls + '--block' : '') + (s === 'tap' ? ' ' + wrapCls + '--tap' : '') + (this.has('card') ? ' ' + wrapCls + '--card' : '') + '" role="' + role + '"' + (this.has('columns') ? ' style="--n:' + esc(this.a('columns')) + '"' : '') + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>');
        this.sync();
      }
    });
    def(childTag, class extends OrrElement {
      static attrs = ['selected', 'disabled', 'icon', 'value', 'count'];
      static focus = true;
      static css = ':host{display:flex;flex:var(--seg-flex,0 0 auto)}:host([block]){flex:1}';
      render() {
        const on = groupSelected(this, tag, childTag, true);
        const card = wrapCls === 'o-choices' && !!this.closest(tag) && this.closest(tag).hasAttribute('card');
        this.html('<button type="button" class="' + (wrapCls === 'o-tabs' ? 'o-tab' : wrapCls === 'o-choices' ? 'o-choice' + (card ? ' o-choice--card' : '') : 'o-seg__opt') + '" style="width:100%" role="' + childRole + '" ' + selAttr + '="' + on + '" tabindex="' + (on ? '0' : '-1') + '"' + (this.has('disabled') ? ' disabled' : '') + '>' +
          (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '<slot></slot>' + (this.has('count') ? '<span class="o-badge o-badge--neutral">' + esc(this.a('count')) + '</span>' : '') + '</button>');
      }
    });
  }
  makeGroup('orr-tabs', 'orr-tab', 'o-tabs', 'tablist', 'tab', 'aria-selected');
  makeGroup('orr-seg', 'orr-seg-opt', 'o-seg', 'radiogroup', 'radio', 'aria-checked');
  /* choice cards (CloudApp-00 Run on / instance size): orr-choices [card] [columns] > orr-choice; the slot is the card's content */
  makeGroup('orr-choices', 'orr-choice', 'o-choices', 'radiogroup', 'radio', 'aria-checked');

  /* ═══ form fields: orr-input, orr-textarea, orr-select ═══ */
  class Field extends OrrElement {
    static focus = true;
    static css = ':host{display:block;min-width:0}:host([inline]){display:inline-block}';
    get value() { const c = this.$('.ctl'); return c ? c.value : this.a('value'); }
    set value(v) { this.setAttribute('value', v); }
    attrChanged(name, v) {
      if (name === 'value') { const c = this.$('.ctl'); if (c && c.value !== (v || '')) c.value = v || ''; return true; }
      return false;
    }
    shell(control) {
      const id = 'f', err = this.a('error'), hint = this.a('hint');
      return '<label class="o-field' + (err ? ' o-field--error' : '') + '" for="' + id + '">' +
        (this.has('label') ? '<span class="o-label">' + esc(this.a('label')) + '</span>' : '') + control +
        (err ? '<span class="o-error" id="m">' + svgIcon('alert', 'xs') + esc(err) + '</span>' : hint ? '<span class="o-hint" id="m">' + esc(hint) + '</span>' : '') + '</label>';
    }
    common() {
      return ' id="f" class="ctl ' + this.ctlClass() + '"' + (this.has('placeholder') ? ' placeholder="' + esc(this.a('placeholder')) + '"' : '') +
        (this.has('disabled') ? ' disabled' : '') + (this.has('readonly') ? ' readonly' : '') + (this.has('required') ? ' required' : '') +
        (this.has('name') ? ' name="' + esc(this.a('name')) + '"' : '') + (this.a('error') ? ' aria-invalid="true"' : '') +
        ((this.a('error') || this.a('hint')) ? ' aria-describedby="m"' : '') + (!this.has('label') && this.has('aria-label') ? ' aria-label="' + esc(this.a('aria-label')) + '"' : '');
    }
    wire() {
      const c = this.$('.ctl');
      c.addEventListener('input', () => emit(this, 'orr-change', { value: c.value }));
    }
  }
  def('orr-input', class extends Field {
    static attrs = ['label', 'placeholder', 'value', 'error', 'hint', 'mono', 'type', 'disabled', 'readonly', 'size', 'icon', 'name', 'required'];
    ctlClass() { return 'o-input' + (this.has('mono') ? ' o-input--mono' : '') + (this.a('size') === 'lg' ? ' o-input--lg' : this.a('size') === 'tap' ? ' o-input--tap' : ''); }
    render() {
      const input = '<input type="' + esc(this.a('type', 'text')) + '" value="' + esc(this.a('value')) + '"' + this.common() + '>';
      this.html(this.shell(this.has('icon') ? '<span class="o-input-wrap"><span class="o-icon" style="width:auto;height:auto">' + svgIcon(this.a('icon'), 'sm') + '</span>' + input + '</span>' : input));
      this.wire();
      this.$('.ctl').addEventListener('keydown', (e) => { if (e.key === 'Enter') emit(this, 'orr-submit', { value: e.target.value }); });
    }
  });
  def('orr-textarea', class extends Field {
    static attrs = ['label', 'placeholder', 'value', 'error', 'hint', 'mono', 'rows', 'disabled', 'readonly', 'name', 'required'];
    ctlClass() { return 'o-textarea' + (this.has('mono') ? ' o-textarea--mono' : ''); }
    render() {
      this.html(this.shell('<textarea rows="' + esc(this.a('rows', '3')) + '"' + this.common() + '>' + esc(this.a('value')) + '</textarea>'));
      this.wire();
    }
  });
  def('orr-select', class extends Field {
    static attrs = ['label', 'value', 'error', 'hint', 'disabled', 'name'];
    static watchChildren = true;
    ctlClass() { return 'o-select'; }
    render() {
      const v = this.a('value');
      const opts = Array.from(this.querySelectorAll('option')).map((o) => {
        const val = o.hasAttribute('value') ? o.getAttribute('value') : o.textContent;
        return '<option value="' + esc(val) + '"' + ((v ? val === v : o.hasAttribute('selected')) ? ' selected' : '') + (o.disabled ? ' disabled' : '') + '>' + esc(o.textContent) + '</option>';
      }).join('');
      this.html(this.shell('<select' + this.common() + '>' + opts + '</select>'));
      const c = this.$('.ctl');
      c.addEventListener('change', () => { this.setAttribute('value', c.value); emit(this, 'orr-change', { value: c.value }); });
    }
  });

  /* ═══ orr-switch / orr-checkbox ═══ */
  function makeToggle(tag, kind) {
    def(tag, class extends OrrElement {
      static attrs = ['checked', 'disabled', 'label', 'indeterminate'];
      static focus = true;
      static css = ':host{display:inline-flex;vertical-align:middle}';
      get checked() { return this.has('checked'); }
      set checked(v) { this.toggleAttribute('checked', !!v); }
      render() {
        const on = this.has('checked'), mixed = kind === 'check' && this.has('indeterminate');
        const box = kind === 'switch' ? '<span class="o-switch__track"></span>' :
          '<span class="o-check__box">' + (mixed ? '<svg viewBox="0 0 24 24" style="opacity:1"><path d="M6 12h12"/></svg>' : '<svg viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5"/></svg>') + '</span>';
        this.html('<button type="button" class="o-' + kind + '" role="' + (kind === 'switch' ? 'switch' : 'checkbox') + '" aria-checked="' + (mixed ? 'mixed' : on) + '"' +
          (this.has('disabled') ? ' disabled aria-disabled="true"' : '') + ' style="background:none;border:0;padding:0;text-align:left">' + box +
          '<span><slot>' + esc(this.a('label')) + '</slot></span></button>');
        this.$('button').addEventListener('click', () => {
          if (this.has('disabled')) return;
          this.removeAttribute('indeterminate');
          this.toggleAttribute('checked', !on);
          emit(this, 'orr-change', { value: !on });
        });
      }
    });
  }
  makeToggle('orr-switch', 'switch');
  makeToggle('orr-checkbox', 'check');

  /* ═══ orr-menu ═══ */
  def('orr-menu', class extends OrrElement {
    static attrs = ['label'];
    static css = ':host{display:inline-block}';
    mounted() {
      this.addEventListener('keydown', (e) => groupKeys(this, 'orr-menu-item', e, false));
    }
    render() { this.html('<div class="o-menu" role="menu"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>'); }
  });
  def('orr-menu-item', class extends OrrElement {
    static attrs = ['icon', 'shortcut', 'danger', 'disabled', 'checked', 'value'];
    static focus = true;
    static css = ':host{display:block}';
    render() {
      this.html('<button type="button" class="o-menu__item' + (this.has('danger') ? ' o-menu__item--danger' : '') + '" role="menuitem" style="width:100%"' + (this.has('disabled') ? ' disabled' : '') + (this.has('checked') ? ' aria-checked="true"' : '') + '>' +
        '<span class="o-icon" style="width:auto;height:auto;display:inline-flex">' + svgIcon(this.a('icon', 'chevron-right'), 'sm') + '</span><span style="flex:1;min-width:0"><slot></slot></span>' +
        (this.has('shortcut') ? '<span class="o-menu__key">' + esc(this.a('shortcut')) + '</span>' : '') + '</button>');
      if (!this.has('icon')) console.warn('[orr] orr-menu-item needs an icon (house rule: icon then text)', this);
      this.$('button').addEventListener('click', () => emit(this, 'orr-select', { value: this.a('value') || this.textContent.trim() }));
    }
  });
  def('orr-menu-sep', class extends OrrElement {
    static css = ':host{display:block}';
    render() { this.html('<div class="o-menu__sep" role="separator"></div>'); }
  });
  def('orr-menu-label', class extends OrrElement {
    static css = ':host{display:block}';
    render() { this.html('<div class="o-menu__label"><slot></slot></div>'); }
  });

  /* ═══ orr-tooltip ═══ wraps its trigger; shows on hover/focus (or always with `open`) */
  def('orr-tooltip', class extends OrrElement {
    static attrs = ['text', 'open', 'placement'];
    static css = ':host{display:inline-flex;position:relative;vertical-align:middle}.o-tip{position:absolute;left:50%;transform:translateX(-50%);white-space:nowrap}' +
      '.o-tip[data-p="top"]{bottom:calc(100% + 6px)}.o-tip[data-p="bottom"]{top:calc(100% + 6px)}';
    mounted() {
      const show = (v) => { const t = this.$('.o-tip'); if (t && !this.has('open')) t.hidden = !v; };
      this.addEventListener('mouseenter', () => show(true));
      this.addEventListener('mouseleave', () => show(false));
      this.addEventListener('focusin', () => show(true));
      this.addEventListener('focusout', () => show(false));
      this.addEventListener('keydown', (e) => { if (e.key === 'Escape') show(false); });
    }
    render() {
      this.html('<slot></slot><span class="o-tip" role="tooltip" data-p="' + esc(this.a('placement', 'top')) + '"' + (this.has('open') ? '' : ' hidden') + '>' + esc(this.a('text')) + '</span>');
    }
  });

  /* ═══ orr-toast / orr-banner ═══ */
  const TONE_ICON = { info: 'info', ok: 'check-circle', warn: 'alert', attn: 'alert', error: 'x-circle', accent: 'sparkle' };
  def('orr-toast', class extends OrrElement {
    static attrs = ['tone', 'heading', 'icon', 'persistent'];
    static css = ':host{display:block}';
    render() {
      const t = this.a('tone', 'info');
      this.html('<div class="o-toast o-toast--' + esc(t) + '" role="' + (t === 'error' ? 'alert' : 'status') + '"><span class="o-toast__ico">' + svgIcon(this.a('icon') || TONE_ICON[t] || 'info', 'md') + '</span>' +
        '<div class="o-toast__body">' + (this.has('heading') ? '<span class="o-toast__title">' + esc(this.a('heading')) + '</span>' : '') + '<span><slot></slot></span></div>' +
        '<div class="o-toast__actions"><slot name="action"></slot>' + (this.has('persistent') ? '' : '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm" type="button" aria-label="Dismiss">' + svgIcon('x', 'sm') + '</button>') + '</div></div>');
      const x = this.$('.o-toast__actions > button');
      if (x) x.addEventListener('click', () => { if (emit(this, 'orr-close', {})) this.hidden = true; });
    }
  });
  def('orr-banner', class extends OrrElement {
    static attrs = ['tone', 'icon', 'flat', 'dismissible'];
    static css = ':host{display:block}';
    render() {
      const t = this.a('tone', 'info');
      this.html('<div class="o-banner o-banner--' + esc(t) + (this.has('flat') ? ' o-banner--flat' : '') + '" role="' + (t === 'error' ? 'alert' : 'status') + '">' + svgIcon(this.a('icon') || TONE_ICON[t] || 'info', 'md') +
        '<div class="o-banner__body"><slot></slot></div><slot name="action"></slot>' +
        (this.has('dismissible') ? '<button class="o-btn o-btn--ghost o-btn--icon o-btn--sm" type="button" aria-label="Dismiss">' + svgIcon('x', 'sm') + '</button>' : '') + '</div>');
      const x = this.$('.o-banner > button');
      if (x) x.addEventListener('click', () => { if (emit(this, 'orr-close', {})) this.hidden = true; });
    }
  });

  /* ═══ orr-skeleton / orr-spinner ═══ */
  def('orr-skeleton', class extends OrrElement {
    static attrs = ['lines', 'w', 'h', 'circle'];
    static css = ':host{display:block}';
    render() {
      const n = Math.max(1, parseInt(this.a('lines', '1'), 10) || 1);
      const w = this.a('w'), h = this.a('h');
      const st = (w ? 'width:' + esc(w) + ';' : '') + (h ? 'height:' + esc(h) + ';' : '');
      let s = '<div role="status" aria-label="Loading">';
      for (let i = 0; i < n; i++) s += '<span class="o-skel o-skel--line' + (this.has('circle') ? ' o-skel--circle' : '') + '" style="' + st + '"></span>';
      this.html(s + '</div>');
    }
  });
  def('orr-spinner', class extends OrrElement {
    static attrs = ['size', 'label'];
    static css = ':host{display:inline-flex;vertical-align:middle;color:var(--ink-3)}';
    render() {
      const s = this.a('size', 'md');
      this.html('<span class="o-spin' + (s !== 'md' ? ' o-spin--' + esc(s) : '') + '" role="status" aria-label="' + esc(this.a('label', 'Loading')) + '"></span>');
    }
  });

  /* ═══ orr-empty ═══ */
  def('orr-empty', class extends OrrElement {
    static attrs = ['icon', 'heading', 'line'];
    static css = ':host{display:block}';
    render() {
      if (this.has('line')) { this.html('<div class="o-empty o-empty--line"><slot></slot><slot name="action"></slot></div>'); return; }
      this.html('<div class="o-empty">' + (this.has('icon') ? '<span class="o-empty__ico">' + svgIcon(this.a('icon'), 'lg') + '</span>' : '') +
        (this.has('heading') ? '<span class="o-empty__title">' + esc(this.a('heading')) + '</span>' : '') +
        '<span class="o-empty__body"><slot></slot></span><span class="o-empty__action" data-slotbox><slot name="action"></slot></span></div>');
      const s = this.$('slot[name="action"]'), box = this.$('[data-slotbox]');
      const sync = () => { box.hidden = !s.assignedNodes().length; };
      s.addEventListener('slotchange', sync); sync();
    }
  });

  /* ═══ orr-card ═══ */
  def('orr-card', class extends OrrElement {
    static attrs = ['heading', 'icon', 'selected', 'hover'];
    static css = ':host{display:block;min-width:0}';
    render() {
      this.html('<section class="o-card' + (this.has('hover') ? ' o-card--hover' : '') + '"' + (this.has('selected') ? ' aria-selected="true"' : '') + '>' +
        '<header class="o-card__head" data-head>' + (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '<slot name="head"><span class="o-card__title">' + esc(this.a('heading')) + '</span></slot><slot name="actions"></slot></header>' +
        '<div class="o-card__body"><slot></slot></div><footer class="o-card__foot" data-foot><slot name="foot"></slot></footer></section>');
      const head = this.$('[data-head]'), foot = this.$('[data-foot]');
      const sync = () => {
        head.hidden = !this.has('heading') && !this.querySelector('[slot="head"],[slot="actions"]');
        foot.hidden = !this.querySelector('[slot="foot"]');
      };
      this.$$('slot').forEach((s) => s.addEventListener('slotchange', sync)); sync();
    }
  });

  /* ═══ orr-row (setting row) ═══ */
  def('orr-row', class extends OrrElement {
    static attrs = ['label', 'hint', 'config', 'wide', 'disabled'];
    static css = ':host{display:block}';
    render() {
      this.html('<div class="o-set-row' + (this.has('wide') ? ' o-set-row--wide' : '') + (this.has('disabled') ? ' o-set-row--dis' : '') + '"><div class="o-set-row__text">' +
        '<span class="o-set-row__label">' + esc(this.a('label')) + (this.has('config') ? '<span class="o-set-row__key">' + esc(this.a('config')) + '</span>' : '') + '</span>' +
        (this.has('hint') ? '<span class="o-set-row__hint">' + esc(this.a('hint')) + '</span>' : '') + '<slot name="hint"></slot></div><div class="o-set-row__ctl"><slot></slot></div></div>');
    }
  });

  /* ═══ orr-set-group ═══ settings section: micro-caps head + rows */
  def('orr-set-group', class extends OrrElement {
    static attrs = ['heading'];
    static css = ':host{display:block}:host(:last-child) .o-set-group{border-bottom:0}';
    render() {
      this.html('<section class="o-set-group">' + (this.has('heading') ? '<h3 class="o-set-group__head">' + esc(this.a('heading')) + '</h3>' : '') + '<slot></slot></section>');
    }
  });

  /* ═══ orr-list / orr-item ═══ */
  def('orr-list', class extends OrrElement {
    static attrs = ['boxed', 'rows', 'label', 'static'];
    static css = ':host{display:block;min-width:0}';
    mounted() {
      this.addEventListener('keydown', (e) => groupKeys(this, 'orr-item', e, false));
      this.addEventListener('click', (e) => {
        const it = e.target.closest('orr-item');
        if (!it || !this.contains(it) || it.hasAttribute('disabled')) return;
        if (!this.has('static')) this.querySelectorAll('orr-item').forEach((x) => x.toggleAttribute('selected', x === it));
        emit(this, 'orr-select', { value: it.getAttribute('value') || it.textContent.trim() });
      });
    }
    render() {
      this.html('<div class="o-list' + (this.has('boxed') ? ' o-list--boxed' : '') + (this.has('rows') ? ' o-list--rows' : '') + '" role="listbox"' + (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + '><slot></slot></div>');
    }
  });
  def('orr-item', class extends OrrElement {
    static attrs = ['selected', 'icon', 'meta', 'sub', 'disabled', 'value', 'size', 'bar'];
    static focus = true;
    static css = ':host{display:block;min-width:0}';
    render() {
      this.html('<button type="button" class="o-item' + (this.a('size') === 'tap' ? ' o-item--tap' : '') + (this.has('bar') || (this.parentElement && this.parentElement.closest('orr-list[bar]')) ? ' o-item--bar' : '') + '" role="option" aria-selected="' + this.has('selected') + '"' + (this.has('disabled') ? ' aria-disabled="true"' : '') + '>' +
        '<slot name="start">' + (this.has('icon') ? svgIcon(this.a('icon'), 'sm') : '') + '</slot>' +
        '<span class="o-item__text"><span class="o-item__title"><slot></slot></span>' + (this.has('sub') ? '<span class="o-item__sub">' + esc(this.a('sub')) + '</span>' : '') + '</span>' +
        (this.has('meta') ? '<span class="o-item__meta">' + esc(this.a('meta')) + '</span>' : '') + '<slot name="end"></slot></button>');
    }
  });

  /* ═══ orr-avatar ═══ */
  def('orr-avatar', class extends OrrElement {
    static attrs = ['name', 'tone', 'size', 'square'];
    static css = ':host{display:inline-flex;vertical-align:middle}';
    render() {
      const n = this.a('name', '?');
      const ini = n.split(/[\s._-]+/).filter(Boolean).slice(0, 2).map((p) => p[0]).join('') || '?';
      let tone = parseInt(this.a('tone'), 10);
      if (!(tone >= 1 && tone <= 7)) { let h = 0; for (const ch of n) h = (h * 31 + ch.charCodeAt(0)) >>> 0; tone = (h % 7) + 1; }
      const s = this.a('size');
      this.html('<span class="o-avatar o-avatar--' + tone + (s === 'sm' || s === 'lg' ? ' o-avatar--' + s : '') + (this.has('square') ? ' o-avatar--sq' : '') + '" role="img" aria-label="' + esc(n) + '">' + esc(ini) + '</span>');
    }
  });

  /* ═══ orr-logo ═══ the Orrery mark, in every agent state, as vector or pixel art.
       <orr-logo state="running" type="pixel" size="24"></orr-logo>
     Which mark is drawn comes from the DOM, not from the element: the nearest ancestor with data-logo (the body,
     a board, a section…) picks monogram | eccentric | rings | parallel | stencil. With none, OrrLogo.fallback is
     used — one line to change for the whole design. Light surfaces come from the nearest data-theme="paper".
       state     static (default) · idle · thinking · running · needs-you · waiting · done · error · offline ·
                 loading (app splash) · loader (in place of a spinner). Aliases: blocked, executing, boot, queued.
       type      default (vector) · pixel (20 × 20 grid, stepped frames)
       size      px of the mark (default 24), or fill to take the host's CSS size. With `wordmark`, the font size.
       wordmark  draw the name: the mark stands in for the O of "orrery".
       plate     the mark on the dark app-icon plate.
       color     any CSS colour (a var() too) for the brand states: the band becomes a two-tone of it (plans, tags).
       shader    the extensions finish: the mark is painted with the colour field the landing uses for extensions —
                 every level's colour under the light-streak texture, drifting slowly (still under reduced motion).
                 With `color`, the field is that colour instead. Any state; vector only (pixel ignores it).
                 <orr-logo shader size="48"></orr-logo>   <orr-logo shader color="#57c98a"></orr-logo>
     Colours are the state tokens (--st-running, --st-blocked, …) so themes recolour it; motion stops under
     prefers-reduced-motion. Native SVG + CSS keyframes inside the shadow root, no JavaScript animation. */
  const OrrLogo = (() => {
    const LOGOS = ['monogram', 'eccentric', 'rings', 'parallel', 'stencil'];
    const STATES = ['static', 'idle', 'thinking', 'running', 'needs-you', 'waiting', 'done', 'error', 'offline', 'loading', 'loader'];
    const ALIAS = { blocked: 'needs-you', needs: 'needs-you', 'needs-you': 'needs-you', executing: 'running', working: 'running', boot: 'loading', queued: 'idle', 'waiting-for-you': 'waiting', spinner: 'loader' };
    const KEY = { 'needs-you': 'blocked', loading: 'boot' };            // internal names used by the generators
    const TOK = { running: ['--st-running', '#3fb6c4'], blocked: ['--st-blocked', '#e06c7a'], waiting: ['--st-waiting', '#d9a441'],
      done: ['--st-done', '#57c98a'], idle: ['--st-idle', '#8a8b8c'], offline: ['--st-offline', '#68696b'], error: ['--sem-del', '#e06c7a'] };
    const BRAND = ['var(--brand-1, #ff5d9e)', 'var(--brand-2, #a855f7)', '#6d6af8'];
    const tok = (k) => 'var(' + TOK[k][0] + ', ' + TOK[k][1] + ')';
    let TINT = null;   // set by draw() while a `color` mark is generated: the brand states take that colour instead
    let SHADE = false; // set by draw() while a `shader` mark is generated: every url(#g) paint becomes the shader field
    // the extensions spectrum: one colour per harness level, in level order (providers … the loop)
    const SPECTRUM = ['#ff5d9e', '#c26cf5', '#8b6cf8', '#6d6af8', '#d9a441', '#57c98a', '#3fb6c4', '#22d3ee', '#ff8a5c'];
    // brand/shader/streaks.jpg at 320 × 160, embedded: no URL resolves inside a shadow root on the canvas
    const TEX = 'data:image/jpeg;base64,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';
    const mixT = (c) => ['color-mix(in oklab, ' + c + ' 65%, white)', c, 'color-mix(in oklab, ' + c + ' 78%, black)'];
    const tones = (k) => (k === 'static' || k === 'thinking' || k === 'boot' || k === 'loader') ? (TINT ? mixT(TINT) : SHADE ? SPECTRUM : BRAND)
      : ['color-mix(in oklab, ' + tok(k) + ' 65%, white)', tok(k), 'color-mix(in oklab, ' + tok(k) + ' 78%, black)'];
    const R = (a) => a * Math.PI / 180;
    const on = (r, a, cx = 100, cy = 100) => [cx + r * Math.cos(R(a)), cy + r * Math.sin(R(a))];
    const f2 = (p) => p[0].toFixed(2) + ' ' + p[1].toFixed(2);
    const arcp = (r, a0, a1, cx = 100, cy = 100) => 'M' + f2(on(r, a0, cx, cy)) + ' A' + r + ' ' + r + ' 0 ' + ((((a1 - a0) % 360) + 360) % 360 > 180 ? 1 : 0) + ' 1 ' + f2(on(r, a1, cx, cy));
    const lin = (id, t) => { const at = t.length === 3 ? [0, .55, 1] : t.map((_, k) => k / (t.length - 1));
      return '<linearGradient id="' + id + '" gradientUnits="userSpaceOnUse" x1="30" y1="30" x2="170" y2="170">' + t.map((c, k) => '<stop offset="' + +at[k].toFixed(3) + '" style="stop-color:' + c + '"/>').join('') + '</linearGradient>'; };
    const still = () => { try { return matchMedia('(prefers-reduced-motion: reduce)').matches; } catch (e) { return false; } };
    // the shader field: the colours, then the streaks on top (overlay), one pattern in the mark's own 200 × 200 space
    const field = (id, t) => lin(id + 'c', t) + '<pattern id="' + id + '" patternUnits="userSpaceOnUse" x="0" y="0" width="200" height="200">'
      + '<rect width="200" height="200" fill="url(#' + id + 'c)"/><image href="' + TEX + '" x="-120" y="-10" width="440" height="220" preserveAspectRatio="none" style="mix-blend-mode:overlay">'
      + '' + '</image></pattern>';
    const grad = (id, t) => SHADE ? field(id, t) : lin(id, t);
    const mask = (id, inner) => '<mask id="' + id + '" maskUnits="userSpaceOnUse" x="-20" y="-20" width="240" height="240"><rect x="-20" y="-20" width="240" height="240" fill="#fff"/>' + inner + '</mask>';

    const KF = {
      spin: '@keyframes spin{from{transform:rotate(0)}to{transform:rotate(360deg)}}',
      spinr: '@keyframes spinr{from{transform:rotate(0)}to{transform:rotate(-360deg)}}',
      breathe: '@keyframes breathe{0%,100%{opacity:.45}50%{opacity:1}}',
      pulse: '@keyframes pulse{0%,100%{transform:scale(.78)}50%{transform:scale(1.08)}}',
      beat: '@keyframes beat{0%,100%{transform:scale(1)}15%{transform:scale(1.14)}30%{transform:scale(1)}}',
      ripple: '@keyframes ripple{0%{transform:scale(1);opacity:.75}100%{transform:scale(2.6);opacity:0}}',
      ripsm: '@keyframes ripsm{0%{transform:scale(1);opacity:.7}100%{transform:scale(1.35);opacity:0}}',
      shake: '@keyframes shake{0%,34%,100%{transform:translateX(0)}4%{transform:translateX(-7px)}10%{transform:translateX(6px)}16%{transform:translateX(-5px)}22%{transform:translateX(3px)}28%{transform:translateX(-1px)}}',
      settle: '@keyframes settle{0%{transform:rotate(-320deg)}42%,100%{transform:rotate(0)}}',
      pop: '@keyframes pop{0%,40%{transform:scale(1)}50%{transform:scale(1.3)}62%,100%{transform:scale(1)}}',
      ripone: '@keyframes ripone{0%,44%{transform:scale(1);opacity:0}46%{opacity:.8}80%,100%{transform:scale(2.6);opacity:0}}',
      rock: '@keyframes rock{0%,100%{transform:rotate(-22deg)}50%{transform:rotate(22deg)}}',
      draw: '@keyframes draw{0%{stroke-dashoffset:var(--len)}30%,100%{stroke-dashoffset:0}}',
      drawl: '@keyframes drawl{0%,12%{stroke-dashoffset:var(--len)}40%,100%{stroke-dashoffset:0}}',
      popin: '@keyframes popin{0%,28%{transform:scale(0)}38%{transform:scale(1.25)}46%,100%{transform:scale(1)}}',
      bootorb: '@keyframes bootorb{0%,46%{transform:rotate(0)}86%,100%{transform:rotate(360deg)}}',
      centre: '@keyframes centre{0%,20%{transform:translate(0,0)}55%,100%{transform:translate(-12px,12px)}}',
      grow: '@keyframes grow{0%,10%{transform:scale(0)}40%,100%{transform:scale(1)}}',
      disc: '@keyframes disc{0%{transform:scale(.4);opacity:0}14%,100%{transform:scale(1);opacity:1}}',
      pt: '@keyframes pt{0%,100%{transform:translate(9px,-3px)}50%{transform:translate(-9px,-3px)}}',
      pb: '@keyframes pb{0%,100%{transform:translate(-9px,3px)}50%{transform:translate(9px,3px)}}',
      ptl: '@keyframes ptl{0%,100%{transform:translate(9px,-3px)}50%{transform:translate(4px,-3px)}}',
      pbl: '@keyframes pbl{0%,100%{transform:translate(-9px,3px)}50%{transform:translate(-4px,3px)}}',
      lift: '@keyframes lift{0%,100%{transform:translate(9px,-3px)}30%,70%{transform:translate(9px,-12px)}}',
      merge_t: '@keyframes merge_t{0%,15%{transform:translate(9px,-3px)}50%,100%{transform:translate(0,0)}}',
      merge_b: '@keyframes merge_b{0%,15%{transform:translate(-9px,3px)}50%,100%{transform:translate(0,0)}}',
      in_t: '@keyframes in_t{0%{transform:translate(90px,-3px);opacity:0}35%,100%{transform:translate(9px,-3px);opacity:1}}',
      in_b: '@keyframes in_b{0%{transform:translate(-90px,3px);opacity:0}35%,100%{transform:translate(-9px,3px);opacity:1}}',
      jit_t: '@keyframes jit_t{0%,40%,100%{transform:translate(9px,-3px)}8%{transform:translate(15px,-8px)}16%{transform:translate(5px,-1px)}24%{transform:translate(12px,-6px)}}',
      jit_b: '@keyframes jit_b{0%,40%,100%{transform:translate(-9px,3px)}8%{transform:translate(-15px,8px)}16%{transform:translate(-5px,1px)}24%{transform:translate(-12px,6px)}}',
      close: '@keyframes close{0%,15%{stroke-width:9px}50%,100%{stroke-width:0}}',
      widen: '@keyframes widen{0%,40%,100%{stroke-width:9px}10%,25%{stroke-width:22px}}',
      sweep: '@keyframes sweep{0%,30%{transform:rotate(-180deg)}70%,100%{transform:rotate(0)}}',
    };
    const BASE = '.rot{transform-box:view-box;transform-origin:100px 100px}.self{transform-box:fill-box;transform-origin:center}';
    const A = (sel, kf, dur, ease) => sel + '{animation:' + kf + ' ' + dur + 's ' + (ease || 'linear') + ' infinite}';
    const EO = 'cubic-bezier(.2,.7,.2,1)', EIO = 'cubic-bezier(.65,0,.35,1)';
    const out = (rules, kfs, defs, body) => ({ css: BASE + kfs.map((k) => KF[k]).join('') + rules.join(''), defs, body });

    /* ── Monogram motion (Motion-01 on the canvas): per state, the loop in seconds, each part's keyframes, and the parts held still.
       Taken from design/brand/motion/monogram/<state>.svg: rerun its extraction when the canvas changes them. ── */
const M2 = {idle:[4.8,{orb:'0%{transform:rotate(0deg)}13.542%{transform:rotate(6.77deg)}22.396%{transform:rotate(8.88deg)}31.25%{transform:rotate(8.31deg)}41.146%{transform:rotate(4.75deg)}62.5%{transform:rotate(-6.36deg)}71.875%{transform:rotate(-8.83deg)}80.729%{transform:rotate(-8.42deg)}90.625%{transform:rotate(-5deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(0deg)}13.542%{transform:rotate(-6.77deg)}22.396%{transform:rotate(-8.88deg)}31.25%{transform:rotate(-8.31deg)}41.146%{transform:rotate(-4.75deg)}62.5%{transform:rotate(6.36deg)}71.875%{transform:rotate(8.83deg)}80.729%{transform:rotate(8.42deg)}90.625%{transform:rotate(5deg)}100%{transform:rotate(0deg)}',mark:'0%{transform:translateX(0px);opacity:0.5}9.896%{transform:translateX(0px);opacity:0.547}23.958%{transform:translateX(0px);opacity:0.734}39.062%{transform:translateX(0px);opacity:0.943}48.958%{transform:translateX(0px);opacity:0.999}58.854%{transform:translateX(0px);opacity:0.962}71.875%{transform:translateX(0px);opacity:0.799}88.542%{transform:translateX(0px);opacity:0.562}98.437%{transform:translateX(0px);opacity:0.501}100%{transform:translateX(0px);opacity:0.5}'},{}],thinking:[5.6,{orb:'0%{transform:rotate(0deg)}4.464%{transform:rotate(12.77deg)}7.589%{transform:rotate(19.57deg)}10.268%{transform:rotate(23.06deg)}12.946%{transform:rotate(23.96deg)}15.625%{transform:rotate(22.17deg)}18.304%{transform:rotate(17.9deg)}21.875%{transform:rotate(9.18deg)}29.464%{transform:rotate(-12.77deg)}32.589%{transform:rotate(-19.57deg)}35.268%{transform:rotate(-23.06deg)}37.946%{transform:rotate(-23.96deg)}40.625%{transform:rotate(-22.17deg)}43.304%{transform:rotate(-17.9deg)}46.875%{transform:rotate(-9.18deg)}54.464%{transform:rotate(12.77deg)}57.589%{transform:rotate(19.57deg)}60.268%{transform:rotate(23.06deg)}62.946%{transform:rotate(23.96deg)}65.625%{transform:rotate(22.17deg)}68.304%{transform:rotate(17.9deg)}71.875%{transform:rotate(9.18deg)}79.464%{transform:rotate(-12.77deg)}82.589%{transform:rotate(-19.57deg)}85.268%{transform:rotate(-23.06deg)}87.946%{transform:rotate(-23.96deg)}90.625%{transform:rotate(-22.17deg)}93.304%{transform:rotate(-17.9deg)}96.875%{transform:rotate(-9.18deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(0deg)}4.464%{transform:rotate(3.3deg)}7.589%{transform:rotate(7.75deg)}10.268%{transform:rotate(13.9deg)}12.946%{transform:rotate(22.64deg)}15.625%{transform:rotate(34.08deg)}18.304%{transform:rotate(48deg)}21.875%{transform:rotate(69.57deg)}29.464%{transform:rotate(118.84deg)}32.589%{transform:rotate(136.89deg)}35.268%{transform:rotate(150.03deg)}37.946%{transform:rotate(160.57deg)}40.625%{transform:rotate(168.42deg)}43.304%{transform:rotate(173.79deg)}46.875%{transform:rotate(177.93deg)}54.464%{transform:rotate(183.3deg)}57.589%{transform:rotate(187.75deg)}60.268%{transform:rotate(193.9deg)}62.946%{transform:rotate(202.64deg)}65.625%{transform:rotate(214.08deg)}68.304%{transform:rotate(228deg)}71.875%{transform:rotate(249.57deg)}79.464%{transform:rotate(298.84deg)}82.589%{transform:rotate(316.89deg)}85.268%{transform:rotate(330.03deg)}87.946%{transform:rotate(340.57deg)}90.625%{transform:rotate(348.42deg)}93.304%{transform:rotate(353.79deg)}96.875%{transform:rotate(357.93deg)}100%{transform:rotate(360deg)}',pl:'0%{transform:scale(0.84);opacity:1}2.232%{transform:scale(0.858);opacity:1}5.357%{transform:scale(0.933);opacity:1}9.375%{transform:scale(1.045);opacity:1}11.607%{transform:scale(1.077);opacity:1}13.839%{transform:scale(1.073);opacity:1}16.518%{transform:scale(1.024);opacity:1}21.875%{transform:scale(0.875);opacity:1}24.107%{transform:scale(0.843);opacity:1}26.339%{transform:scale(0.847);opacity:1}29.018%{transform:scale(0.896);opacity:1}34.375%{transform:scale(1.045);opacity:1}36.607%{transform:scale(1.077);opacity:1}38.839%{transform:scale(1.073);opacity:1}41.518%{transform:scale(1.024);opacity:1}46.875%{transform:scale(0.875);opacity:1}49.107%{transform:scale(0.843);opacity:1}51.339%{transform:scale(0.847);opacity:1}54.018%{transform:scale(0.896);opacity:1}59.375%{transform:scale(1.045);opacity:1}61.607%{transform:scale(1.077);opacity:1}63.839%{transform:scale(1.073);opacity:1}66.518%{transform:scale(1.024);opacity:1}71.875%{transform:scale(0.875);opacity:1}74.107%{transform:scale(0.843);opacity:1}76.339%{transform:scale(0.847);opacity:1}79.018%{transform:scale(0.896);opacity:1}84.375%{transform:scale(1.045);opacity:1}86.607%{transform:scale(1.077);opacity:1}88.839%{transform:scale(1.073);opacity:1}91.518%{transform:scale(1.024);opacity:1}96.875%{transform:scale(0.875);opacity:1}99.107%{transform:scale(0.843);opacity:1}100%{transform:scale(0.84);opacity:1}'},{}],running:[1.6,{orb:'0%{transform:rotate(0deg)}9.375%{transform:rotate(43.75deg)}15.625%{transform:rotate(71.22deg)}21.875%{transform:rotate(96.4deg)}28.125%{transform:rotate(118.9deg)}34.375%{transform:rotate(138.72deg)}40.625%{transform:rotate(156.25deg)}59.375%{transform:rotate(203.75deg)}65.625%{transform:rotate(221.28deg)}71.875%{transform:rotate(241.1deg)}78.125%{transform:rotate(263.6deg)}84.375%{transform:rotate(288.78deg)}90.625%{transform:rotate(316.25deg)}100%{transform:rotate(360deg)}',un:'0%{transform:rotate(0deg)}9.375%{transform:rotate(-43.75deg)}15.625%{transform:rotate(-71.22deg)}21.875%{transform:rotate(-96.4deg)}28.125%{transform:rotate(-118.9deg)}34.375%{transform:rotate(-138.72deg)}40.625%{transform:rotate(-156.25deg)}59.375%{transform:rotate(-203.75deg)}65.625%{transform:rotate(-221.28deg)}71.875%{transform:rotate(-241.1deg)}78.125%{transform:rotate(-263.6deg)}84.375%{transform:rotate(-288.78deg)}90.625%{transform:rotate(-316.25deg)}100%{transform:rotate(-360deg)}'},{tr:'opacity:1'}],blocked:[1.5,{pl:'0%{transform:scale(1);opacity:1}1.667%{transform:scale(1.021);opacity:1}3.333%{transform:scale(1.077);opacity:1}6.667%{transform:scale(1.21);opacity:1}8.333%{transform:scale(1.239);opacity:1}10%{transform:scale(1.226);opacity:1}11.667%{transform:scale(1.176);opacity:1}15%{transform:scale(1.04);opacity:1}16.667%{transform:scale(1.003);opacity:1}18.333%{transform:scale(1.001);opacity:1}20%{transform:scale(1.019);opacity:1}25%{transform:scale(1.137);opacity:1}26.667%{transform:scale(1.15);opacity:1}28.333%{transform:scale(1.137);opacity:1}33.333%{transform:scale(1.019);opacity:1}35%{transform:scale(1.001);opacity:1}100%{transform:scale(1);opacity:1}',b0:'0%{opacity:1;stroke-dashoffset:0px}16.667%{opacity:0.856;stroke-dashoffset:0px}41.667%{opacity:0.752;stroke-dashoffset:0px}88.333%{opacity:0.694;stroke-dashoffset:0px}100%{opacity:0.689;stroke-dashoffset:0px}',r0:'0%{transform:scale(1);opacity:0}1.667%{transform:scale(1);opacity:0}3.333%{transform:scale(1.05);opacity:0.033}5%{transform:scale(1.172);opacity:0.313}6.667%{transform:scale(1.288);opacity:0.646}8.333%{transform:scale(1.398);opacity:0.778}13.333%{transform:scale(1.692);opacity:0.714}18.333%{transform:scale(1.939);opacity:0.65}23.333%{transform:scale(2.142);opacity:0.586}28.333%{transform:scale(2.305);opacity:0.523}35%{transform:scale(2.468);opacity:0.438}41.667%{transform:scale(2.578);opacity:0.353}50%{transform:scale(2.659);opacity:0.247}61.667%{transform:scale(2.697);opacity:0.098}68.333%{transform:scale(2.7);opacity:0.013}70%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}',r1:'0%{transform:scale(1);opacity:0}20%{transform:scale(1);opacity:0}21.667%{transform:scale(1.055);opacity:0.046}25%{transform:scale(1.228);opacity:0.451}26.667%{transform:scale(1.308);opacity:0.5}31.667%{transform:scale(1.522);opacity:0.459}38.333%{transform:scale(1.754);opacity:0.404}45%{transform:scale(1.93);opacity:0.349}51.667%{transform:scale(2.059);opacity:0.294}60%{transform:scale(2.164);opacity:0.225}70%{transform:scale(2.228);opacity:0.143}85%{transform:scale(2.25);opacity:0.019}86.667%{transform:scale(2.25);opacity:0.006}88.333%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],waiting:[3.2,{bob:'0%{transform:translate(0px,0px)}13.281%{transform:translate(0.58px,-0.58px)}40.625%{transform:translate(3.24px,-3.24px)}53.125%{transform:translate(3.5px,-3.5px)}67.188%{transform:translate(2.6px,-2.6px)}90.625%{transform:translate(0.3px,-0.3px)}100%{transform:translate(0px,0px)}',r0:'0%{transform:scale(1);opacity:0}14.062%{transform:scale(1);opacity:0}14.844%{transform:scale(1.046);opacity:0.028}15.625%{transform:scale(1.092);opacity:0.099}18.75%{transform:scale(1.264);opacity:0.514}19.531%{transform:scale(1.305);opacity:0.577}20.312%{transform:scale(1.345);opacity:0.596}26.563%{transform:scale(1.632);opacity:0.542}33.594%{transform:scale(1.893);opacity:0.481}40.625%{transform:scale(2.096);opacity:0.42}48.438%{transform:scale(2.262);opacity:0.352}57.031%{transform:scale(2.383);opacity:0.278}67.188%{transform:scale(2.463);opacity:0.19}81.25%{transform:scale(2.498);opacity:0.068}89.062%{transform:scale(2.5);opacity:0}89.844%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],done:[3.2,{orb:'0%{transform:rotate(-360deg)}0.781%{transform:rotate(-330.88deg)}1.562%{transform:rotate(-303.24deg)}2.344%{transform:rotate(-277.06deg)}3.125%{transform:rotate(-252.29deg)}3.906%{transform:rotate(-228.91deg)}4.688%{transform:rotate(-206.86deg)}5.469%{transform:rotate(-186.11deg)}6.25%{transform:rotate(-166.63deg)}7.031%{transform:rotate(-148.39deg)}7.812%{transform:rotate(-131.33deg)}8.594%{transform:rotate(-115.43deg)}9.375%{transform:rotate(-100.64deg)}10.156%{transform:rotate(-86.94deg)}10.938%{transform:rotate(-74.28deg)}11.719%{transform:rotate(-62.62deg)}12.5%{transform:rotate(-51.94deg)}13.281%{transform:rotate(-42.18deg)}14.062%{transform:rotate(-33.33deg)}14.844%{transform:rotate(-25.32deg)}15.625%{transform:rotate(-18.14deg)}16.406%{transform:rotate(-11.75deg)}17.188%{transform:rotate(-6.1deg)}18.75%{transform:rotate(3.12deg)}20.312%{transform:rotate(9.79deg)}21.875%{transform:rotate(14.22deg)}23.438%{transform:rotate(16.7deg)}25%{transform:rotate(17.54deg)}27.344%{transform:rotate(16.36deg)}30.469%{transform:rotate(11.8deg)}35.156%{transform:rotate(3.37deg)}37.5%{transform:rotate(0.61deg)}40.625%{transform:rotate(0deg)}100%{transform:rotate(0deg)}',un:'0%{transform:rotate(360deg)}0.781%{transform:rotate(330.88deg)}1.562%{transform:rotate(303.24deg)}2.344%{transform:rotate(277.06deg)}3.125%{transform:rotate(252.29deg)}3.906%{transform:rotate(228.91deg)}4.688%{transform:rotate(206.86deg)}5.469%{transform:rotate(186.11deg)}6.25%{transform:rotate(166.63deg)}7.031%{transform:rotate(148.39deg)}7.812%{transform:rotate(131.33deg)}8.594%{transform:rotate(115.43deg)}9.375%{transform:rotate(100.64deg)}10.156%{transform:rotate(86.94deg)}10.938%{transform:rotate(74.28deg)}11.719%{transform:rotate(62.62deg)}12.5%{transform:rotate(51.94deg)}13.281%{transform:rotate(42.18deg)}14.062%{transform:rotate(33.33deg)}14.844%{transform:rotate(25.32deg)}15.625%{transform:rotate(18.14deg)}16.406%{transform:rotate(11.75deg)}17.188%{transform:rotate(6.1deg)}18.75%{transform:rotate(-3.12deg)}20.312%{transform:rotate(-9.79deg)}21.875%{transform:rotate(-14.22deg)}23.438%{transform:rotate(-16.7deg)}25%{transform:rotate(-17.54deg)}27.344%{transform:rotate(-16.36deg)}30.469%{transform:rotate(-11.8deg)}35.156%{transform:rotate(-3.37deg)}37.5%{transform:rotate(-0.61deg)}40.625%{transform:rotate(0deg)}100%{transform:rotate(0deg)}',pl:'0%{transform:scale(1);opacity:1}35.156%{transform:scale(1);opacity:1}35.938%{transform:scale(1.011);opacity:1}36.719%{transform:scale(1.037);opacity:1}38.281%{transform:scale(1.12);opacity:1}40.625%{transform:scale(1.262);opacity:1}41.406%{transform:scale(1.295);opacity:1}42.188%{transform:scale(1.315);opacity:1}42.969%{transform:scale(1.32);opacity:1}43.75%{transform:scale(1.309);opacity:1}44.531%{transform:scale(1.283);opacity:1}46.094%{transform:scale(1.2);opacity:1}48.438%{transform:scale(1.058);opacity:1}49.219%{transform:scale(1.025);opacity:1}50%{transform:scale(1.005);opacity:1}100%{transform:scale(1);opacity:1}',hl:'0%{transform:rotate(0deg);opacity:0}40.625%{transform:rotate(0deg);opacity:0}42.969%{transform:rotate(0.83deg);opacity:0.155}44.531%{transform:rotate(3.86deg);opacity:0.254}46.094%{transform:rotate(10.59deg);opacity:0.344}46.875%{transform:rotate(15.8deg);opacity:0.386}47.656%{transform:rotate(22.5deg);opacity:0.424}48.438%{transform:rotate(30.86deg);opacity:0.46}49.219%{transform:rotate(41.08deg);opacity:0.491}50%{transform:rotate(53.33deg);opacity:0.52}50.781%{transform:rotate(67.81deg);opacity:0.544}51.562%{transform:rotate(84.69deg);opacity:0.564}52.344%{transform:rotate(104.17deg);opacity:0.58}53.125%{transform:rotate(126.42deg);opacity:0.591}53.906%{transform:rotate(151.64deg);opacity:0.598}55.469%{transform:rotate(208.36deg);opacity:0.598}56.25%{transform:rotate(233.58deg);opacity:0.591}57.031%{transform:rotate(255.83deg);opacity:0.58}57.812%{transform:rotate(275.31deg);opacity:0.564}58.594%{transform:rotate(292.19deg);opacity:0.544}59.375%{transform:rotate(306.67deg);opacity:0.52}60.156%{transform:rotate(318.92deg);opacity:0.491}60.938%{transform:rotate(329.14deg);opacity:0.46}61.719%{transform:rotate(337.5deg);opacity:0.424}62.5%{transform:rotate(344.2deg);opacity:0.386}63.281%{transform:rotate(349.41deg);opacity:0.344}64.844%{transform:rotate(356.14deg);opacity:0.254}66.406%{transform:rotate(359.17deg);opacity:0.155}68.75%{transform:rotate(360deg);opacity:0}100%{transform:rotate(360deg);opacity:0}',tr:'0%{opacity:1}26.563%{opacity:0}100%{opacity:0}',r0:'0%{transform:scale(1);opacity:0}40.625%{transform:scale(1);opacity:0}41.406%{transform:scale(1.124);opacity:0.179}42.188%{transform:scale(1.242);opacity:0.523}42.969%{transform:scale(1.355);opacity:0.764}44.531%{transform:scale(1.561);opacity:0.744}46.875%{transform:scale(1.83);opacity:0.68}49.219%{transform:scale(2.052);opacity:0.616}51.562%{transform:scale(2.233);opacity:0.552}54.688%{transform:scale(2.417);opacity:0.468}57.812%{transform:scale(2.545);opacity:0.382}61.719%{transform:scale(2.642);opacity:0.276}66.406%{transform:scale(2.691);opacity:0.149}71.094%{transform:scale(2.7);opacity:0.021}71.875%{transform:scale(1);opacity:0}100%{transform:scale(1);opacity:0}'},{}],error:[2.6,{pl:'0%{transform:scale(1);opacity:1}36.538%{transform:scale(1);opacity:1}37.5%{transform:scale(1);opacity:0.883}39.423%{transform:scale(1);opacity:0.317}40.385%{transform:scale(1);opacity:0.2}41.346%{transform:scale(1);opacity:0.317}43.269%{transform:scale(1);opacity:0.883}44.231%{transform:scale(1);opacity:1}48.077%{transform:scale(1);opacity:1}49.038%{transform:scale(1);opacity:0.883}50.962%{transform:scale(1);opacity:0.317}51.923%{transform:scale(1);opacity:0.2}52.885%{transform:scale(1);opacity:0.317}54.808%{transform:scale(1);opacity:0.883}55.769%{transform:scale(1);opacity:1}100%{transform:scale(1);opacity:1}',mark:'0%{transform:translateX(0px);opacity:1}0.962%{transform:translateX(-1.09px);opacity:1}2.885%{transform:translateX(-5.91px);opacity:1}3.846%{transform:translateX(-7px);opacity:1}4.808%{transform:translateX(-6.15px);opacity:1}5.769%{transform:translateX(-3.98px);opacity:1}7.692%{transform:translateX(1.89px);opacity:1}8.654%{transform:translateX(4.41px);opacity:1}9.615%{transform:translateX(5.85px);opacity:1}10.577%{transform:translateX(5.73px);opacity:1}11.538%{transform:translateX(4.28px);opacity:1}14.423%{transform:translateX(-2.88px);opacity:1}15.385%{transform:translateX(-4.53px);opacity:1}16.346%{transform:translateX(-4.97px);opacity:1}17.308%{transform:translateX(-4.17px);opacity:1}19.231%{transform:translateX(-0.6px);opacity:1}20.192%{transform:translateX(1.27px);opacity:1}21.154%{transform:translateX(2.61px);opacity:1}22.115%{transform:translateX(2.99px);opacity:1}24.038%{transform:translateX(1.91px);opacity:1}26.923%{transform:translateX(-0.63px);opacity:1}28.846%{transform:translateX(-0.95px);opacity:1}33.654%{transform:translateX(0px);opacity:1}100%{transform:translateX(0px);opacity:1}',b0:'0%{opacity:1;stroke-dashoffset:0px}33.654%{opacity:0.989;stroke-dashoffset:0px}35.577%{opacity:0.914;stroke-dashoffset:0px}40.385%{opacity:0.642;stroke-dashoffset:0px}42.308%{opacity:0.6;stroke-dashoffset:0px}63.462%{opacity:0.611;stroke-dashoffset:0px}68.269%{opacity:0.713;stroke-dashoffset:0px}76.923%{opacity:0.958;stroke-dashoffset:0px}80.769%{opacity:1;stroke-dashoffset:0px}100%{opacity:1;stroke-dashoffset:0px}'},{}],boot:[3.6,{orb:'0%{transform:rotate(0deg)}43.75%{transform:rotate(0.18deg)}45.833%{transform:rotate(1.44deg)}47.917%{transform:rotate(4.86deg)}49.306%{transform:rotate(8.87deg)}50.694%{transform:rotate(14.65deg)}52.083%{transform:rotate(22.5deg)}53.472%{transform:rotate(32.75deg)}54.167%{transform:rotate(38.88deg)}54.861%{transform:rotate(45.73deg)}55.556%{transform:rotate(53.33deg)}56.25%{transform:rotate(61.74deg)}56.944%{transform:rotate(70.99deg)}57.639%{transform:rotate(81.11deg)}58.333%{transform:rotate(92.16deg)}59.028%{transform:rotate(104.17deg)}59.722%{transform:rotate(117.17deg)}60.417%{transform:rotate(131.22deg)}61.111%{transform:rotate(146.35deg)}61.806%{transform:rotate(162.59deg)}63.194%{transform:rotate(197.41deg)}63.889%{transform:rotate(213.65deg)}64.583%{transform:rotate(228.78deg)}65.278%{transform:rotate(242.83deg)}65.972%{transform:rotate(255.83deg)}66.667%{transform:rotate(267.84deg)}67.361%{transform:rotate(278.89deg)}68.056%{transform:rotate(289.01deg)}68.75%{transform:rotate(298.26deg)}69.444%{transform:rotate(306.67deg)}70.139%{transform:rotate(314.27deg)}70.833%{transform:rotate(321.12deg)}72.222%{transform:rotate(332.69deg)}73.611%{transform:rotate(341.71deg)}75%{transform:rotate(348.48deg)}76.389%{transform:rotate(353.33deg)}78.472%{transform:rotate(357.71deg)}80.556%{transform:rotate(359.57deg)}93.056%{transform:rotate(360deg)}100%{transform:rotate(360deg)}',un:'0%{transform:rotate(0deg)}43.75%{transform:rotate(-0.18deg)}45.833%{transform:rotate(-1.44deg)}47.917%{transform:rotate(-4.86deg)}49.306%{transform:rotate(-8.87deg)}50.694%{transform:rotate(-14.65deg)}52.083%{transform:rotate(-22.5deg)}53.472%{transform:rotate(-32.75deg)}54.167%{transform:rotate(-38.88deg)}54.861%{transform:rotate(-45.73deg)}55.556%{transform:rotate(-53.33deg)}56.25%{transform:rotate(-61.74deg)}56.944%{transform:rotate(-70.99deg)}57.639%{transform:rotate(-81.11deg)}58.333%{transform:rotate(-92.16deg)}59.028%{transform:rotate(-104.17deg)}59.722%{transform:rotate(-117.17deg)}60.417%{transform:rotate(-131.22deg)}61.111%{transform:rotate(-146.35deg)}61.806%{transform:rotate(-162.59deg)}63.194%{transform:rotate(-197.41deg)}63.889%{transform:rotate(-213.65deg)}64.583%{transform:rotate(-228.78deg)}65.278%{transform:rotate(-242.83deg)}65.972%{transform:rotate(-255.83deg)}66.667%{transform:rotate(-267.84deg)}67.361%{transform:rotate(-278.89deg)}68.056%{transform:rotate(-289.01deg)}68.75%{transform:rotate(-298.26deg)}69.444%{transform:rotate(-306.67deg)}70.139%{transform:rotate(-314.27deg)}70.833%{transform:rotate(-321.12deg)}72.222%{transform:rotate(-332.69deg)}73.611%{transform:rotate(-341.71deg)}75%{transform:rotate(-348.48deg)}76.389%{transform:rotate(-353.33deg)}78.472%{transform:rotate(-357.71deg)}80.556%{transform:rotate(-359.57deg)}93.056%{transform:rotate(-360deg)}100%{transform:rotate(-360deg)}',pl:'0%{transform:scale(0);opacity:1}23.611%{transform:scale(0);opacity:1}24.306%{transform:scale(0.263);opacity:1}25%{transform:scale(0.486);opacity:1}25.694%{transform:scale(0.673);opacity:1}26.389%{transform:scale(0.827);opacity:1}27.083%{transform:scale(0.95);opacity:1}27.778%{transform:scale(1.047);opacity:1}28.472%{transform:scale(1.12);opacity:1}29.167%{transform:scale(1.174);opacity:1}29.861%{transform:scale(1.21);opacity:1}31.25%{transform:scale(1.244);opacity:1}33.333%{transform:scale(1.244);opacity:1}34.722%{transform:scale(1.19);opacity:1}37.5%{transform:scale(1.033);opacity:1}38.194%{transform:scale(1.009);opacity:1}40.278%{transform:scale(1);opacity:1}100%{transform:scale(1);opacity:1}',mark:'0%{transform:translateX(0px);opacity:1}91.667%{transform:translateX(0px);opacity:1}92.361%{transform:translateX(0px);opacity:0.98}93.056%{transform:translateX(0px);opacity:0.926}94.444%{transform:translateX(0px);opacity:0.741}97.222%{transform:translateX(0px);opacity:0.259}98.611%{transform:translateX(0px);opacity:0.074}99.306%{transform:translateX(0px);opacity:0.02}100%{transform:translateX(0px);opacity:0}',hl:'0%{transform:rotate(0deg);opacity:0}79.167%{transform:rotate(0deg);opacity:0}80.556%{transform:rotate(1.44deg);opacity:0.185}81.25%{transform:rotate(4.86deg);opacity:0.272}81.944%{transform:rotate(11.52deg);opacity:0.353}82.639%{transform:rotate(22.5deg);opacity:0.424}83.333%{transform:rotate(38.88deg);opacity:0.485}84.028%{transform:rotate(61.74deg);opacity:0.535}84.722%{transform:rotate(92.16deg);opacity:0.571}85.417%{transform:rotate(131.22deg);opacity:0.593}86.806%{transform:rotate(228.78deg);opacity:0.593}87.5%{transform:rotate(267.84deg);opacity:0.571}88.194%{transform:rotate(298.26deg);opacity:0.535}88.889%{transform:rotate(321.12deg);opacity:0.485}89.583%{transform:rotate(337.5deg);opacity:0.424}90.278%{transform:rotate(348.48deg);opacity:0.353}90.972%{transform:rotate(355.14deg);opacity:0.272}91.667%{transform:rotate(358.56deg);opacity:0.185}93.056%{transform:rotate(360deg);opacity:0}100%{transform:rotate(360deg);opacity:0}',tr:'0%{opacity:0}41.667%{opacity:0}46.528%{opacity:0.577}51.389%{opacity:1}73.611%{opacity:1}78.472%{opacity:0.577}83.333%{opacity:0}100%{opacity:0}',b0:'0%{opacity:1;stroke-dashoffset:351.86px}2.778%{opacity:1;stroke-dashoffset:350.45px}4.861%{opacity:1;stroke-dashoffset:344.32px}6.25%{opacity:1;stroke-dashoffset:335.83px}7.639%{opacity:1;stroke-dashoffset:322.59px}9.028%{opacity:1;stroke-dashoffset:303.55px}10.417%{opacity:1;stroke-dashoffset:277.64px}11.111%{opacity:1;stroke-dashoffset:261.78px}11.806%{opacity:1;stroke-dashoffset:243.82px}12.5%{opacity:1;stroke-dashoffset:223.61px}13.194%{opacity:1;stroke-dashoffset:201.02px}14.583%{opacity:1;stroke-dashoffset:150.84px}15.278%{opacity:1;stroke-dashoffset:128.25px}15.972%{opacity:1;stroke-dashoffset:108.04px}16.667%{opacity:1;stroke-dashoffset:90.08px}18.056%{opacity:1;stroke-dashoffset:60.34px}19.444%{opacity:1;stroke-dashoffset:38px}20.833%{opacity:1;stroke-dashoffset:21.99px}22.222%{opacity:1;stroke-dashoffset:11.26px}24.306%{opacity:1;stroke-dashoffset:2.75px}27.083%{opacity:1;stroke-dashoffset:0.02px}100%{opacity:1;stroke-dashoffset:0px}'},{}],loader:[2.8,{orb:'0%{transform:rotate(0deg)}100%{transform:rotate(720deg)}',un:'0%{transform:rotate(0deg)}100%{transform:rotate(-720deg)}',arc:'0%{stroke-dasharray:77.41px 351.86px}4.464%{stroke-dasharray:80.02px 351.86px}8.929%{stroke-dasharray:87.66px 351.86px}13.393%{stroke-dasharray:99.72px 351.86px}19.643%{stroke-dasharray:122.18px 351.86px}33.036%{stroke-dasharray:176.6px 351.86px}38.393%{stroke-dasharray:194.11px 351.86px}42.857%{stroke-dasharray:204.5px 351.86px}47.321%{stroke-dasharray:210.17px 351.86px}51.786%{stroke-dasharray:210.7px 351.86px}56.25%{stroke-dasharray:206.03px 351.86px}60.714%{stroke-dasharray:196.53px 351.86px}66.071%{stroke-dasharray:179.83px 351.86px}74.107%{stroke-dasharray:148.01px 351.86px}83.036%{stroke-dasharray:111.92px 351.86px}88.393%{stroke-dasharray:94.41px 351.86px}92.857%{stroke-dasharray:84.03px 351.86px}97.321%{stroke-dasharray:78.35px 351.86px}100%{stroke-dasharray:77.41px 351.86px}'},{}]};
    const M2_TRAIL = ['running', 'done', 'boot'];   // the states whose gap leaves a trail behind the planet
    const M2_TR = Array.from({ length: 12 }, (_, i) => [...on(56, -49.5 - 4.5 * i), 23.5 - 1.5 * i]);
    // one part's value at t (0..1) in a state's loop: rot (deg), sc, tx, ty, o, off (dash offset), da (dash length)
    const M2K = {};
    const m2at = (s, part, k, t, d) => {
      const body = M2[s] && M2[s][1][part];
      if (!body) return k === 'o' && M2[s] && M2[s][2][part] ? parseFloat(M2[s][2][part].split(':')[1]) : d;
      const key = s + '/' + part;
      const stops = M2K[key] || (M2K[key] = [...body.matchAll(/([\d.]+)%\{([^}]*)\}/g)].map(([, at, decls]) => {
        const v = { at: +at / 100 }, num = (re) => { const m = re.exec(decls); return m && m.slice(1).map(Number); };
        const rot = num(/rotate\((-?[\d.]+)deg\)/), sc = num(/scale\((-?[\d.]+)\)/), tx = num(/translateX\((-?[\d.]+)px\)/), tr = num(/translate\((-?[\d.]+)px,\s*(-?[\d.]+)px\)/);
        const o = num(/opacity:(-?[\d.]+)/), off = num(/stroke-dashoffset:(-?[\d.]+)px/), da = num(/stroke-dasharray:(-?[\d.]+)px/);
        if (rot) v.rot = rot[0]; if (sc) v.sc = sc[0]; if (tx) v.tx = tx[0]; if (tr) { v.tx = tr[0]; v.ty = tr[1]; }
        if (o) v.o = o[0]; if (off) v.off = off[0]; if (da) v.da = da[0];
        return v;
      }));
      if (!(k in stops[0])) return d;
      let i = 0; while (i < stops.length - 2 && stops[i + 1].at <= t) i++;
      const a = stops[i], b = stops[i + 1] || a;
      return b.at > a.at ? a[k] + (b[k] - a[k]) * Math.min(1, Math.max(0, (t - a.at) / (b.at - a.at))) : a[k];
    };
    /* ── vector generators: (state key, light surface?) → { css, defs, body } in a 200-unit box ── */
    const V = {
      // Motion-01: every part rests where the logo draws it; M2 moves them, the same loop for vector and pixel
      monogram(s, light) {
        const P = on(56, -45), cx = P[0].toFixed(2), cy = P[1].toFixed(2), [dur, kf, still] = M2[s] || [0, {}, {}];
        const trail = M2_TRAIL.includes(s) ? '<g class="tr" opacity="0">' + M2_TR.map(([x, y, r]) => '<circle cx="' + x.toFixed(2) + '" cy="' + y.toFixed(2) + '" r="' + r + '" fill="#000" opacity=".15"/>').join('') + '</g>' : '';
        const defs = grad('g', tones(s)) + mask('m', trail + '<circle cx="' + cx + '" cy="' + cy + '" r="26" fill="#000"/>');
        const B = (cls, stroke, extra) => '<circle' + (cls ? ' class="' + cls + '"' : '') + ' cx="100" cy="100" r="56" stroke="' + stroke + '" stroke-width="32" transform="rotate(-45 100 100' + (extra || '') + ')"';
        const off = s === 'offline';
        const band = '<g mask="url(#m)"><g class="un rot">' + B('b0', off ? tok('offline') : 'url(#g)') + ' stroke-dasharray="351.86" opacity="' + (off ? .55 : s === 'loader' ? .2 : 1) + '"/>'
          + (s === 'done' || s === 'boot' ? '<g class="hl rot" opacity="0">' + B('', '#fff') + ' stroke-dasharray="64 351.86"/></g>' : '') + '</g>'
          + (s === 'loader' ? B('arc', 'url(#g)', ') translate(0 200) scale(1 -1') + ' stroke-dasharray="105.56 351.86"/>' : '') + '</g>';
        const rings = ['r0', 'r1'].filter((r) => kf[r]).map((r) => '<circle class="' + r + ' self" cx="' + cx + '" cy="' + cy + '" r="16" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>').join('');
        const planet = off ? '<circle cx="' + cx + '" cy="' + cy + '" r="14" fill="none" stroke="#a1a1aa" stroke-width="4"/>'
          : '<g class="bob"><circle class="pl self" cx="' + cx + '" cy="' + cy + '" r="16" fill="' + (light ? '#18181b' : '#fff') + '"/></g>';
        const css = BASE + Object.keys(kf).map((p) => '@keyframes m2_' + s + '_' + p + '{' + kf[p] + '}.' + p + '{animation:m2_' + s + '_' + p + ' ' + dur + 's linear infinite}').join('')
          + Object.keys(still).map((p) => '.' + p + '{' + still[p] + '}').join('') + '@media (prefers-reduced-motion:reduce){.mark,.mark *{animation:none!important}}';
        return { css, defs, body: '<g class="mark"><g class="orb rot">' + band + rings + planet + '</g></g>' };
      },
      eccentric(s) {
        const t = tones(s), paint = s === 'offline' ? tok('offline') : 'url(#g)';
        const defs = grad('g', t) + mask('m', '<g class="orb rot"><g class="cn"><circle class="ct self" cx="112" cy="88" r="42" fill="#000"/></g></g>');
        const disc = s === 'offline'
          ? '<path d="M100 28 A72 72 0 1 1 99.99 28 Z M154 88 A42 42 0 1 0 154 88.01 Z" fill="none" stroke="' + tok('offline') + '" stroke-width="4"/>'
          : '<circle class="disc self" cx="100" cy="100" r="72" fill="' + paint + '" mask="url(#m)"/>';
        const rip = (s === 'blocked' || s === 'waiting') ? '<circle class="rip self" cx="100" cy="100" r="72" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.disc', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.orb', 'rock', 2.4, 'ease-in-out')], ['rock']], running: [[A('.orb', 'spin', 2.2)], ['spin']],
          blocked: [[A('.rip', 'ripsm', 1.4, 'ease-out'), A('.disc', 'beat', 1.4, 'ease-in-out')], ['ripsm', 'beat']],
          waiting: [[A('.rip', 'ripsm', 2.6, 'ease-out')], ['ripsm']], done: [[A('.cn', 'centre', 3, EO)], ['centre']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out')], ['shake']],
          boot: [[A('.disc', 'disc', 3.2, EO), A('.ct', 'grow', 3.2, EO), A('.orb', 'bootorb', 3.2, EIO)], ['disc', 'grow', 'bootorb']],
          loader: [[A('.orb', 'spin', 1.1)], ['spin']] }[s];
        return out(R_[0], R_[1], defs, '<g class="mark">' + rip + disc + '</g>');
      },
      rings(s, light) {
        const t = tones(s), arcs = s === 'offline' ? tok('offline') : 'url(#g)';
        const sun = s === 'idle' ? '#d4d4d8' : (light ? 'url(#g)' : '#fff');
        const oL = 2 * Math.PI * 68, mL = 2 * Math.PI * 40;
        let outer = '<path class="ao" d="' + arcp(68, -20, 290) + '" stroke="' + arcs + '" stroke-width="18" stroke-linecap="round" style="--len:' + (oL * 310 / 360).toFixed(1) + 'px" stroke-dasharray="' + (oL * 310 / 360).toFixed(1) + ' 999"/>';
        let mid = '<path class="am" d="' + arcp(40, 160, 460) + '" stroke="' + arcs + '" stroke-width="16" stroke-linecap="round" style="--len:' + (mL * 300 / 360).toFixed(1) + 'px" stroke-dasharray="' + (mL * 300 / 360).toFixed(1) + ' 999"/>';
        const pd = on(68, -45), pdot = s === 'done' ? '' : '<circle class="pd self" cx="' + pd[0].toFixed(2) + '" cy="' + pd[1].toFixed(2) + '" r="9" fill="' + arcs + '"/>';
        let extraKF = '';
        if (s === 'done') {
          outer = '<circle class="ao" cx="100" cy="100" r="68" stroke="' + arcs + '" stroke-width="18" stroke-dasharray="' + (oL * 310 / 360).toFixed(1) + ' ' + (oL * 50 / 360).toFixed(1) + '" transform="rotate(-20 100 100)"/>';
          mid = '<circle class="am" cx="100" cy="100" r="40" stroke="' + arcs + '" stroke-width="16" stroke-dasharray="' + (mL * 300 / 360).toFixed(1) + ' ' + (mL * 60 / 360).toFixed(1) + '" transform="rotate(160 100 100)"/>';
          extraKF = '@keyframes close_o{0%,15%{stroke-dasharray:' + (oL * 310 / 360).toFixed(1) + ' ' + (oL * 50 / 360).toFixed(1) + '}50%,100%{stroke-dasharray:' + oL.toFixed(1) + ' 0}}'
            + '@keyframes close_m{0%,15%{stroke-dasharray:' + (mL * 300 / 360).toFixed(1) + ' ' + (mL * 60 / 360).toFixed(1) + '}50%,100%{stroke-dasharray:' + mL.toFixed(1) + ' 0}}';
        }
        const sunel = s === 'offline' ? '<circle cx="100" cy="100" r="10" fill="none" stroke="#a1a1aa" stroke-width="4"/>' : '<circle class="sun self" cx="100" cy="100" r="12" fill="' + sun + '"/>';
        const rip = (s === 'blocked' || s === 'waiting' || s === 'done') ? '<circle class="rip self" cx="100" cy="100" r="12" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.sun', 'pulse', 1.4, 'ease-in-out'), A('.gm', 'rock', 3, 'ease-in-out')], ['pulse', 'rock']],
          running: [[A('.go', 'spin', 5), A('.gm', 'spinr', 2.6)], ['spin', 'spinr']],
          blocked: [[A('.rip', 'ripple', 1.4, 'ease-out'), A('.sun', 'beat', 1.4, 'ease-in-out')], ['ripple', 'beat']],
          waiting: [[A('.rip', 'ripple', 2.6, 'ease-out')], ['ripple']],
          done: [[A('.ao', 'close_o', 3, EO), A('.am', 'close_m', 3, EO), A('.rip', 'ripone', 3, 'ease-out')], ['ripone']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out')], ['shake']],
          boot: [[A('.ao', 'draw', 3.2, EIO), A('.am', 'drawl', 3.2, EIO), A('.sun,.pd', 'popin', 3.2, EO)], ['draw', 'drawl', 'popin']],
          loader: [[A('.go', 'spin', 1.6), A('.gm', 'spinr', 1)], ['spin', 'spinr']] }[s];
        const o = out(R_[0], R_[1], grad('g', t), '<g class="mark"><g class="go rot">' + outer + pdot + '</g><g class="gm rot">' + mid + '</g>' + rip + sunel + '</g>');
        o.css += extraKF; return o;
      },
      parallel(s) {
        const t = tones(s), off = s === 'offline', paint = off ? tok('offline') : 'url(#g)';
        const top = '<g class="t"><path d="' + arcp(56, 180, 360) + '" stroke="' + paint + '" stroke-width="30"/></g>';
        const bot = '<g class="b"><path d="' + arcp(56, 0, 180) + '" stroke="' + paint + '" stroke-width="30"/></g>';
        const base = off ? '.t{transform:translate(16px,-6px)}.b{transform:translate(-16px,6px)}' : '.t{transform:translate(9px,-3px)}.b{transform:translate(-9px,3px)}';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.t', 'ptl', 2.4, 'ease-in-out'), A('.b', 'pbl', 2.4, 'ease-in-out')], ['ptl', 'pbl']],
          running: [[A('.t', 'pt', 1.4, 'ease-in-out'), A('.b', 'pb', 1.4, 'ease-in-out')], ['pt', 'pb']],
          blocked: [[A('.t', 'lift', 1.4, EO)], ['lift']], waiting: [[A('.mark', 'breathe', 2.6, 'ease-in-out')], ['breathe']],
          done: [[A('.t', 'merge_t', 3, EO), A('.b', 'merge_b', 3, EO)], ['merge_t', 'merge_b']],
          error: [[A('.t', 'jit_t', 2.4, 'ease-in-out'), A('.b', 'jit_b', 2.4, 'ease-in-out')], ['jit_t', 'jit_b']],
          boot: [[A('.t', 'in_t', 3.2, EO), A('.b', 'in_b', 3.2, EO)], ['in_t', 'in_b']],
          loader: [[A('.t', 'pt', .9, 'ease-in-out'), A('.b', 'pb', .9, 'ease-in-out')], ['pt', 'pb']] }[s];
        return out([base].concat(R_[0]), R_[1], grad('g', t), '<g class="mark"' + (off ? ' opacity=".45"' : '') + '>' + top + bot + '</g>');
      },
      stencil(s) {
        const t = tones(s), off = s === 'offline', paint = off ? tok('offline') : 'url(#g)';
        const defs = grad('g', t) + mask('m', '<g class="cut rot"><path class="cl" d="M' + f2(on(100, -45)) + ' L' + f2(on(100, 135)) + '" stroke="#000" stroke-width="' + (off ? 16 : 9) + '"/></g>');
        const ring = off
          ? '<g mask="url(#m)"><circle cx="100" cy="100" r="72" stroke="' + paint + '" stroke-width="4"/><circle cx="100" cy="100" r="36" stroke="' + paint + '" stroke-width="4"/></g>'
          : '<g mask="url(#m)"><circle class="ring" cx="100" cy="100" r="54" stroke="' + paint + '" stroke-width="36" transform="rotate(-45 100 100)" style="--len:339.3px" stroke-dasharray="339.3"/></g>';
        const rip = (s === 'blocked' || s === 'waiting') ? '<circle class="rip self" cx="100" cy="100" r="72" fill="none" stroke="' + tok(s) + '" stroke-width="3" opacity="0"/>' : '';
        const R_ = { static: [[], []], offline: [[], []], idle: [[A('.mark', 'breathe', 3.2, 'ease-in-out')], ['breathe']],
          thinking: [[A('.cut', 'rock', 2.4, 'ease-in-out')], ['rock']], running: [[A('.cut', 'spin', 2)], ['spin']],
          blocked: [[A('.rip', 'ripsm', 1.4, 'ease-out'), A('.ring', 'breathe', 1.4, 'ease-in-out')], ['ripsm', 'breathe']],
          waiting: [[A('.rip', 'ripsm', 2.6, 'ease-out')], ['ripsm']], done: [[A('.cl', 'close', 3, EO)], ['close']],
          error: [[A('.mark', 'shake', 2.4, 'ease-in-out'), A('.cl', 'widen', 2.4, 'ease-in-out')], ['shake', 'widen']],
          boot: [[A('.ring', 'draw', 3.2, EIO), A('.cut', 'sweep', 3.2, EIO)], ['draw', 'sweep']],
          loader: [[A('.cut', 'spin', .9)], ['spin']] }[s];
        return out(R_[0], R_[1], defs, '<g class="mark">' + rip + ring + '</g>');
      },
    };

    /* ── pixel: each state sampled frame by frame on a grid, played with stepped CSS ── */
    const ease = (p) => { p = Math.max(0, Math.min(1, p)); return 1 - Math.pow(1 - p, 3); };
    const easeio = (p) => { p = Math.max(0, Math.min(1, p)); return p < .5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2; };
    const lerpK = (t, k) => { for (let i = 0; i < k.length - 1; i++) { const [t0, v0] = k[i], [t1, v1] = k[i + 1]; if (t >= t0 && t <= t1) return v0 + (v1 - v0) * (t1 > t0 ? (t - t0) / (t1 - t0) : 0); } return k[k.length - 1][1]; };
    const SHAKE = [[0, 0], [.04, -7], [.10, 6], [.16, -5], [.22, 3], [.28, -1], [.34, 0], [1, 0]];
    const ang = (x, y, cx = 100, cy = 100) => ((Math.atan2(y - cy, x - cx) * 180 / Math.PI) % 360 + 360) % 360;
    const inSpan = (a, a0, sp) => ((((a - a0) % 360) + 360) % 360) <= sp;
    const disc = (cx, cy, r) => (x, y) => (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r;
    const ring = (cx, cy, r, w) => (x, y) => Math.abs(Math.hypot(x - cx, y - cy) - r) <= w / 2;
    const arcS = (cx, cy, r, w, a0, sp, caps = true) => {
      const e0 = on(r, a0, cx, cy), e1 = on(r, a0 + sp, cx, cy);
      return (x, y) => (Math.abs(Math.hypot(x - cx, y - cy) - r) <= w / 2 && inSpan(ang(x, y, cx, cy), ((a0 % 360) + 360) % 360, sp))
        || (caps && sp > 0 && (Math.hypot(x - e0[0], y - e0[1]) <= w / 2 || Math.hypot(x - e1[0], y - e1[1]) <= w / 2));
    };
    const minus = (a, b) => (x, y) => a(x, y) && !b(x, y);
    const ripL = (cx, cy, r0, grow, p, col, until = .75) => p > until ? null : [ring(cx, cy, r0 * (1 + grow * p), 9), col, 1 - p / until];
    const bandCol = (T) => (x, y) => { const d = ((x + y) / 2 - 30) / 140; return d < .36 ? T[0] : d < .68 ? T[1] : T[2]; };
    const breatheA = (t) => .45 + .55 * (.5 - .5 * Math.cos(2 * Math.PI * t));
    const S = {
      // the vector's M2 loop, sampled at t: same parts, same rest pose (pixel planet 10 and gap 30, as the canvas's pixel frames)
      monogram(s, t, light) {
        const T = tones(s), L = [], g = (part, k, d) => m2at(s, part, k, t, d);
        const orb = g('orb', 'rot', 0), rb = orb + g('un', 'rot', 0), mo = g('mark', 'o', 1);
        const P = on(56, -45 + orb), h = disc(P[0], P[1], 30), bc = bandCol(T);
        // the gradient turns with the band: read its colour where the cell was before the turn
        const col = (r) => (x, y) => { const c = Math.cos(R(-r)), n = Math.sin(R(-r)); return bc(100 + (x - 100) * c - (y - 100) * n, 100 + (x - 100) * n + (y - 100) * c); };
        if (s === 'offline') return [[[minus(ring(100, 100, 56, 32), h), tok('offline'), .55], [ring(P[0], P[1], 12, 9), '#a1a1aa', 1]], 0];
        const span = 360 * (1 - g('b0', 'off', 0) / 351.86), bo = g('b0', 'o', s === 'loader' ? .2 : 1);
        L.push([minus(span >= 359.9 ? ring(100, 100, 56, 32) : arcS(100, 100, 56, 32, -45 + rb, span, false), h), col(rb), bo * mo]);
        if (s === 'loader') { const sp = g('arc', 'da', 105.56) / 351.86 * 360; L.push([minus(arcS(100, 100, 56, 32, -45 + orb - sp, sp, false), h), col(rb), mo]); }
        const hl = g('hl', 'o', 0);
        if (hl > .02) L.push([minus(arcS(100, 100, 56, 32, -45 + rb + g('hl', 'rot', 0), 64 / 351.86 * 360, false), h), '#fff', hl * mo]);
        for (const r of ['r0', 'r1']) { const ro = g(r, 'o', 0); if (ro > .02) L.push([ring(P[0], P[1], 14 * g(r, 'sc', 1), 9), tok(s), ro * mo]); }
        // the bob moves the planet in the orb's turned frame
        const bx = g('bob', 'tx', 0), by = g('bob', 'ty', 0), c = Math.cos(R(orb)), n = Math.sin(R(orb)), pr = 10 * g('pl', 'sc', 1);
        if (pr > 0) L.push([disc(P[0] + bx * c - by * n, P[1] + bx * n + by * c, pr), light ? '#18181b' : '#fff', g('pl', 'o', 1) * mo]);
        // shortcut: the trail (M2_TR) is left out of the pixel mark; at 20 or 40 squares it reads as noise. Add it if a board shows it pixelated.
        return [L, g('mark', 'tx', 0)];
      },
      eccentric(s, t) {
        const T = tones(s), L = []; let dx = 0, th = 0, f = 1, al = 1, cs = 1, ds = 1;
        if (s === 'running' || s === 'loader') th = 360 * t;
        if (s === 'thinking') th = 22 * Math.sin(2 * Math.PI * t);
        if (s === 'done') f = t > .2 ? 1 - ease((t - .2) / .35) : 1;
        if (s === 'boot') { ds = lerpK(t, [[0, .4], [.14, 1], [1, 1]]); cs = t > .1 ? ease((t - .1) / .3) : 0; th = t > .46 ? 360 * easeio((t - .46) / .4) : 0; }
        if (s === 'idle') al = breatheA(t);
        if (s === 'error') dx = lerpK(t, SHAKE);
        const ox = 12 * f, oy = -12 * f, c = Math.cos(R(th)), sn = Math.sin(R(th));
        if (s === 'offline') return [[[ring(100, 100, 67, 10), tok('offline'), 1], [ring(112, 88, 46, 10), tok('offline'), 1]], 0];
        L.push([minus(disc(100, 100, 72 * ds), disc(100 + ox * c - oy * sn, 100 + ox * sn + oy * c, 42 * cs)), bandCol(T), al]);
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, 72, .32, t, tok(s)));
        return [L, dx];
      },
      rings(s, t, light) {
        const T = tones(s), L = []; let dx = 0, to = 0, tm = 0, so = 310, sm = 300, sr = 12, al = 1, pdot = true;
        if (s === 'running' || s === 'loader') { to = 360 * t; tm = -720 * t; }
        if (s === 'thinking') { sr = 12 * (.78 + .3 * (.5 - .5 * Math.cos(2 * Math.PI * t))); tm = 22 * Math.sin(2 * Math.PI * t); }
        if (s === 'blocked' && t < .3) sr = 12 * (1 + .14 * Math.sin(Math.PI * t / .3));
        if (s === 'done') { const k = t > .15 ? ease((t - .15) / .35) : 0; so = 310 + 50 * k; sm = 300 + 60 * k; pdot = false; }
        if (s === 'boot') { so = 310 * easeio(t / .3); sm = t > .12 ? 300 * easeio((t - .12) / .28) : 0; sr = t < .28 ? 0 : 12 * lerpK(t, [[.28, 0], [.38, 1.25], [.46, 1], [1, 1]]); }
        if (s === 'idle') al = breatheA(t);
        if (s === 'error') dx = lerpK(t, SHAKE);
        const col = s === 'offline' ? tok('offline') : bandCol(T);
        if (so > 0) L.push([arcS(100, 100, 68, 18, -20 + to, Math.min(so, 360), so < 360), col, al]);
        if (sm > 0) L.push([arcS(100, 100, 40, 16, 160 + tm, Math.min(sm, 360), sm < 360), col, al]);
        if (pdot && (s !== 'boot' || t > .28)) { const p = on(68, -45 + to); L.push([disc(p[0], p[1], 10), col, al]); }
        if (s === 'offline') { L.push([ring(100, 100, 10, 9), '#a1a1aa', 1]); return [L, 0]; }
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, sr, 1.6, t, tok(s)));
        if (s === 'done' && t > .44 && t < .85) L.push(ripL(100, 100, 12, 1.6, (t - .44) / .41, tok('done'), 1));
        if (sr > 0) L.push([disc(100, 100, sr), s === 'idle' ? '#d4d4d8' : (light ? T[1] : '#fff'), s === 'idle' ? al : 1]);
        return [L, dx];
      },
      parallel(s, t) {
        const T = tones(s), L = []; let tp = [9, -3], bt = [-9, 3], al = 1; const c = Math.cos(2 * Math.PI * t);
        if (s === 'running' || s === 'loader') { tp = [9 * c, -3]; bt = [-9 * c, 3]; }
        if (s === 'thinking') { tp = [6.5 + 2.5 * c, -3]; bt = [-6.5 - 2.5 * c, 3]; }
        if (s === 'blocked') tp = [9, -3 - 9 * (t >= .3 && t <= .7 ? 1 : (t < .3 ? t / .3 : (1 - t) / .3))];
        if (s === 'done') { const k = t > .15 ? ease((t - .15) / .35) : 0; tp = [9 * (1 - k), -3 * (1 - k)]; bt = [-9 * (1 - k), 3 * (1 - k)]; }
        if (s === 'error') { const j = lerpK(t, [[0, 0], [.08, 1], [.16, -.6], [.24, .5], [.4, 0], [1, 0]]); tp = [9 + 6 * j, -3 - 5 * j]; bt = [-9 - 6 * j, 3 + 5 * j]; }
        if (s === 'boot') { const k = ease(t / .35); tp = [9 + 81 * (1 - k), -3]; bt = [-9 - 81 * (1 - k), 3]; }
        if (s === 'idle' || s === 'waiting') al = breatheA(t);
        if (s === 'offline') { tp = [16, -6]; bt = [-16, 6]; al = .45; }
        const col = s === 'offline' ? tok('offline') : bandCol(T);
        L.push([(x, y) => Math.abs(Math.hypot(x - 100 - tp[0], y - 100 - tp[1]) - 56) <= 15 && y <= 100 + tp[1], col, al]);
        L.push([(x, y) => Math.abs(Math.hypot(x - 100 - bt[0], y - 100 - bt[1]) - 56) <= 15 && y >= 100 + bt[1], col, al]);
        return [L, 0];
      },
      stencil(s, t) {
        const T = tones(s), L = []; let dx = 0, th = 0, cw = 16, al = 1, rev = 360;
        if (s === 'running' || s === 'loader') th = 360 * t;
        if (s === 'thinking') th = 22 * Math.sin(2 * Math.PI * t);
        if (s === 'done') cw = t > .15 ? 16 * (1 - ease((t - .15) / .35)) : 16;
        if (s === 'error') { dx = lerpK(t, SHAKE); cw = lerpK(t, [[0, 16], [.1, 28], [.25, 28], [.4, 16], [1, 16]]); }
        if (s === 'boot') { rev = 360 * easeio(t / .3); th = t > .3 ? -180 + 180 * easeio((t - .3) / .4) : -180; }
        if (s === 'idle') al = breatheA(t);
        if (s === 'blocked') al = .6 + .4 * (.5 + .5 * Math.cos(2 * Math.PI * t));
        if (s === 'offline') { cw = 24; al = .55; }
        const n = [Math.cos(R(45 + th)), Math.sin(R(45 + th))];
        const cut = (x, y) => Math.abs((x - 100) * n[0] + (y - 100) * n[1]) <= cw / 2;
        const body = rev < 360 ? arcS(100, 100, 54, 36, -45, rev, false) : ring(100, 100, 54, 36);
        L.push([minus(body, cut), s === 'offline' ? tok('offline') : bandCol(T), al]);
        if (s === 'blocked' || s === 'waiting') L.push(ripL(100, 100, 72, .32, t, tok(s)));
        return [L, dx];
      },
    };
    const TIMING = { static: [1, 1], idle: [8, 3.2], thinking: [8, 1.4], running: [16, 1.8], blocked: [10, 1.4], waiting: [12, 2.6], done: [20, 3], error: [16, 2.4], offline: [1, 1], boot: [24, 3.2], loader: [12, 1] };
    const TIMING_O = { 'monogram/idle': [12, 4.8], 'monogram/thinking': [28, 5.6], 'monogram/running': [16, 1.6], 'monogram/blocked': [15, 1.5], 'monogram/waiting': [16, 3.2], 'monogram/done': [32, 3.2], 'monogram/error': [26, 2.6], 'monogram/boot': [36, 3.6], 'monogram/loader': [28, 2.8],
      'rings/running': [24, 5.2], 'rings/loader': [16, 1.6], 'eccentric/running': [16, 2.2], 'parallel/running': [14, 1.4], 'parallel/loader': [10, .9], 'stencil/running': [16, 2], 'stencil/loader': [12, .9], 'eccentric/loader': [12, 1.1] };
    const SUB = 4;
    function raster(layers, dx, G) {
      const cell = 200 / G, offs = []; for (let i = 0; i < SUB; i++) offs.push((i + .5) / SUB * cell);
      const grid = new Map();
      for (let gy = 0; gy < G; gy++) for (let gx = 0; gx < G; gx++) {
        const votes = new Map();
        for (const oy of offs) for (const ox of offs) {
          const x = gx * cell + ox - dx, y = gy * cell + oy; let key = null;
          for (const [shape, col, al] of layers) if (shape(x, y)) key = (typeof col === 'function' ? col(gx * cell + cell / 2, gy * cell + cell / 2) : col) + '|' + (Math.round(al * 100) / 100);
          votes.set(key, (votes.get(key) || 0) + 1);
        }
        let best = null, bv = 0; for (const [k, v] of votes) if (k !== null && v > bv) { best = k; bv = v; }
        if (best !== null && bv >= SUB * SUB * .4) grid.set(gx + ',' + gy, best);
      }
      return grid;
    }
    function framePaths(grid, G, ox = 0, oy = 0, unit) {
      const cell = unit || 200 / G, by = new Map();
      for (const [k, v] of grid) { const [gx, gy] = k.split(',').map(Number); if (!by.has(v)) by.set(v, []); by.get(v).push([gy, gx]); }
      let o = '';
      for (const [key, cells] of by) {
        cells.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
        let d = '';
        for (let i = 0; i < cells.length;) {
          const [gy, gx] = cells[i]; let j = i;
          while (j + 1 < cells.length && cells[j + 1][0] === gy && cells[j + 1][1] === cells[j][1] + 1) j++;
          const w = (j - i + 1) * cell; d += 'M' + +((gx + ox) * cell).toFixed(3) + ' ' + +((gy + oy) * cell).toFixed(3) + 'h' + +w.toFixed(3) + 'v' + +cell.toFixed(3) + 'h-' + +w.toFixed(3) + 'z'; i = j + 1;
        }
        const [col, al] = key.split('|');
        o += '<path d="' + d + '" style="fill:' + col + '"' + (+al < 1 ? ' fill-opacity="' + al + '"' : '') + '/>';
      }
      return o;
    }
    function frames(logo, s, light, G) {
      const [N, D] = s === 'static' ? [1, 1] : (TIMING_O[logo + '/' + s] || TIMING[s]);
      const grids = [];
      for (let i = 0; i < N; i++) { const [L, dx] = S[logo](s === 'static' && logo !== 'monogram' ? 'thinking' : s, s === 'static' ? .5 : i / N, light); grids.push(raster(L.filter(Boolean), dx, G)); }
      return { N, D, grids };
    }
    function pixel(logo, s, light, G = 20) {
      const { N, D, grids } = frames(logo, s, light, G);
      if (N === 1) return { css: '', defs: '', body: '<g shape-rendering="crispEdges">' + framePaths(grids[0], G) + '</g>' };
      const dt = D / N;
      const body = grids.map((g, i) => '<g class="f f' + i + '" style="animation-delay:-' + (((N - i) % N) * dt).toFixed(3) + 's">' + framePaths(g, G) + '</g>').join('');
      return { css: '.f{visibility:hidden;animation:fr ' + D + 's step-end infinite}@keyframes fr{0%{visibility:visible}' + (100 / N).toFixed(4) + '%{visibility:hidden}100%{visibility:hidden}}@media (prefers-reduced-motion:reduce){.f{animation:none}.f0{visibility:visible}}',
        defs: '', body: '<g shape-rendering="crispEdges">' + body + '</g>' };
    }

    /* ── pixel wordmark: the mark on a 14-cell grid as the O, then r r e r y in a matching pixel font ── */
    const GLYPH = {
      r: ['##.####', '#######', '###....', '##.....', '##.....', '##.....', '##.....', '##.....', '##.....', '##.....'],
      e: ['.######.', '########', '##....##', '##....##', '########', '########', '##......', '##......', '########', '.#######'],
      y: ['##....##', '##....##', '##....##', '##....##', '##....##', '##....##', '##....##', '########', '.#######', '......##', '......##', '########', '#######.'],
    };
    function pixelWord(logo, s, light) {
      const G = 14, { N, D, grids } = frames(logo, s, light, G);
      let minX = G, maxX = 0, minY = G, maxY = 0;
      for (const g of grids) for (const k of g.keys()) { const [x, y] = k.split(',').map(Number); minX = Math.min(minX, x); maxX = Math.max(maxX, x); minY = Math.min(minY, y); maxY = Math.max(maxY, y); }
      if (minX > maxX) { minX = 0; maxX = G - 1; minY = 0; maxY = G - 1; }
      const xh = 10, ox = -minX, oy = (xh - 1) - maxY + 3;            // O sits on the baseline (row 12); 3 rows of headroom for the planet
      let x = maxX - minX + 1 + 2, letters = '';
      for (const ch of 'rrery') {
        const g = GLYPH[ch]; let d = '';
        g.forEach((row, ry) => { for (let rx = 0; rx < row.length; rx++) if (row[rx] === '#') d += 'M' + (x + rx) + ' ' + (ry + 3) + 'h1v1h-1z'; });
        letters += d; x += g[0].length + 1;
      }
      const W = x - 1, H = 3 + 13, mark = (g) => framePaths(g, G, ox, oy, 1);
      const body = N === 1 ? mark(grids[0]) : grids.map((g, i) => '<g class="f f' + i + '" style="animation-delay:-' + (((N - i) % N) * (D / N)).toFixed(3) + 's">' + mark(g) + '</g>').join('');
      const css = N === 1 ? '' : '.f{visibility:hidden;animation:fr ' + D + 's step-end infinite}@keyframes fr{0%{visibility:visible}' + (100 / N).toFixed(4) + '%{visibility:hidden}100%{visibility:hidden}}@media (prefers-reduced-motion:reduce){.f{animation:none}.f0{visibility:visible}}';
      return { W, H, css, svg: '<g shape-rendering="crispEdges">' + body + '<path d="' + letters + '" fill="currentColor"/></g>' };
    }

    const cache = new Map();
    const memo = (k, f) => { if (!cache.has(k)) cache.set(k, f()); return cache.get(k); };
    const api = {
      LOGOS, STATES, fallback: 'monogram',
      /** the logo in effect for an element: nearest data-logo up the tree (across shadow roots), else the fallback */
      resolve(el) {
        for (let n = el; n; n = n.parentNode || n.host) {
          if (n.nodeType === 1 && n.hasAttribute('data-logo')) {
            const v = n.getAttribute('data-logo');
            if (LOGOS.includes(v)) return v;
            warnOnce('logo:' + v, '[orr-logo] data-logo="' + v + '" is not a logo. Use one of: ' + LOGOS.join(', ') + '.');
          }
        }
        return LOGOS.includes(api.fallback) ? api.fallback : 'monogram';
      },
      light(el) { for (let n = el; n; n = n.parentNode || n.host) if (n.nodeType === 1 && n.hasAttribute('data-theme')) return n.getAttribute('data-theme') === 'paper'; return false; },
      state(v) { v = (v || 'static').toLowerCase(); if (v.indexOf('{{') === 0) return 'static'; v = ALIAS[v] || v; if (!STATES.includes(v)) { warnOnce('state:' + v, '[orr-logo] state="' + v + '" is unknown. Use one of: ' + STATES.join(', ') + '.'); v = 'static'; } return v; },
      /** markup for one mark: { css, defs, body } in a 200-unit box (memoised); `grid`: squares across it, pixel type only, 20 by default */
      draw(logo, state, type, light, color, shader, grid) {
        const s = KEY[state] || state;
        const sh = !!shader && type !== 'pixel';
        return memo([logo, s, type, light, color || '', sh ? 'sh' : '', grid || ''].join('/'), () => { TINT = color || null; SHADE = sh; try { return type === 'pixel' ? pixel(logo, s, light, grid) : V[logo](s, light); } finally { TINT = null; SHADE = false; } });
      },
      word(logo, state, light, color) { const s = KEY[state] || state; return memo(['w', logo, s, light, color || ''].join('/'), () => { TINT = color || null; try { return pixelWord(logo, s, light); } finally { TINT = null; } }); },
      /** switch the mark everywhere in this document */
      use(logo) { document.documentElement.setAttribute('data-logo', logo); },
    };
    const warned = new Set();
    function warnOnce(k, m) { if (!warned.has(k)) { warned.add(k); console.warn(m); } }
    return api;
  })();
  window.OrrLogo = OrrLogo;
  // the whole design's mark lives on <html data-logo>; change OrrLogo.fallback (or the attribute) to switch every board
  try { if (!document.documentElement.hasAttribute('data-logo')) document.documentElement.setAttribute('data-logo', OrrLogo.fallback); } catch (e) {}

  const logoLive = new Set();
  def('orr-logo', class extends OrrElement {
    static attrs = ['state', 'type', 'size', 'wordmark', 'plate', 'label', 'color', 'shader', 'grid'];
    static css = ':host{display:inline-flex;align-items:center;vertical-align:middle;line-height:1} :host([wordmark]){display:inline;vertical-align:baseline;line-height:inherit}'
      + ' .m{display:inline-block;flex:none;position:relative} .m svg{display:block;width:100%;height:100%;overflow:visible}'
      + ' .plate{border-radius:22%;background:var(--brand-plate,#090a0f);display:inline-flex;align-items:center;justify-content:center}'
      + ' .w{display:inline;white-space:nowrap;font:inherit} .w .m{display:inline-block;width:.6em;height:.6em;vertical-align:-.035em;margin:0 .035em 0 .03em}'
      + ' .pw{display:inline-block;vertical-align:-.16em;color:currentColor}';
    mounted() { logoLive.add(this); }
    unmounted() { logoLive.delete(this); }
    render() {
      const logo = OrrLogo.resolve(this), state = OrrLogo.state(this.a('state')), light = OrrLogo.light(this);
      let type = (this.a('type', 'default') || 'default').toLowerCase();
      if (type !== 'default' && type !== 'pixel') { console.warn('[orr-logo] type="' + type + '" is unknown. Use default or pixel.'); type = 'default'; }
      const label = this.a('label') || ('Orrery' + (state === 'static' ? '' : ' · ' + state));
      this._key = [logo, state, type, light, this.a('color'), this.has('shader')].join('/');
      const fill = this.a('size') === 'fill', size = fill ? 0 : (parseFloat(this.a('size', '24')) || 24);
      if (fill) this.style.display = this.style.display || 'inline-block';
      const box = (k) => fill ? 'width:' + (k * 100) + '%;height:' + (k * 100) + '%' : 'width:' + (size * k).toFixed(1) + 'px;height:' + (size * k).toFixed(1) + 'px';
      if (this.has('wordmark')) {
        if (this.has('size')) this.style.fontSize = size + 'px';
        if (type === 'pixel') {
          const w = OrrLogo.word(logo, state, light, this.a('color')), u = .053;          // one font pixel = 0.053em, so the O is one x-height
          this.html('<style>' + w.css + '</style><span class="pw" role="img" aria-label="' + esc(label) + '" style="width:' + (w.W * u).toFixed(3) + 'em;height:' + (w.H * u).toFixed(3) + 'em"><svg viewBox="0 0 ' + w.W + ' ' + w.H + '" width="100%" height="100%">' + w.svg + '</svg></span>');
          return;
        }
        const d = OrrLogo.draw(logo, state, type, light, this.a('color'), this.has('shader'));
        this.html('<style>' + d.css + '</style><span class="w" role="img" aria-label="' + esc(label) + '"><span class="m"><svg viewBox="26 26 148 148" fill="none"><defs>' + d.defs + '</defs>' + d.body + '</svg></span><span aria-hidden="true">rrery</span></span>'); this.syncMotion();
        return;
      }
      const d = OrrLogo.draw(logo, state, type, light, this.a('color'), this.has('shader'), parseInt(this.a('grid'), 10) || undefined);
      const svg = '<svg viewBox="0 0 200 200" fill="none" role="img" aria-label="' + esc(label) + '"><defs>' + d.defs + '</defs>' + d.body + '</svg>';
      const inner = this.has('plate')
        ? '<span class="m plate" style="' + box(1) + '"><span class="m" style="' + box(.78) + '">' + svg + '</span></span>'
        : '<span class="m" style="' + box(1) + '">' + svg + '</span>';
      this.html('<style>' + d.css + '</style>' + inner);
      this.syncMotion();
    }
    // A mask's content animates on its own clock in Chrome, so a planet and the gap cut around it drift apart.
    // Give every animation in the mark one start time, two frames after render, once the mask's have started too.
    syncMotion() {
      const root = this.shadowRoot || this;
      if (!root.getAnimations || !document.timeline) return;
      requestAnimationFrame(() => requestAnimationFrame(() => {
        const t0 = document.timeline.currentTime;
        root.getAnimations().forEach((a) => { try { a.startTime = t0; } catch (e) {} });
      }));
    }
    refresh() { const k = [OrrLogo.resolve(this), OrrLogo.state(this.a('state')), (this.a('type', 'default') || 'default').toLowerCase(), OrrLogo.light(this), this.a('color'), this.has('shader')].join('/'); if (k !== this._key) this.render(); }
  });
  // data-logo / data-theme can change anywhere above an element: re-check every live logo when they do
  try {
    new MutationObserver(() => logoLive.forEach((el) => el.refresh())).observe(document.documentElement, { attributes: true, subtree: true, attributeFilter: ['data-logo', 'data-theme'] });
  } catch (e) {}

  /* ═══ orr-mark ═══ kept so older markup keeps working; it is <orr-logo> with the static state. Prefer <orr-logo>. */
  def('orr-mark', class extends customElements.get('orr-logo') {});

  /* ═══ orr-meter ═══ */
  def('orr-meter', class extends OrrElement {
    static attrs = ['value', 'max', 'tone', 'label', 'size'];
    static css = ':host{display:block;min-width:0}';
    render() {
      const v = parseFloat(this.a('value', '0')) || 0, m = parseFloat(this.a('max', '100')) || 100;
      const pct = Math.max(0, Math.min(100, (v / m) * 100));
      let tone = this.a('tone');
      if (!tone && pct >= 90) tone = 'danger'; else if (!tone && pct >= 75) tone = 'attn';
      this.html('<div class="o-meter' + (tone ? ' o-meter--' + esc(tone) : '') + (this.a('size') === 'lg' ? ' o-meter--lg' : '') + '" role="meter" aria-valuemin="0" aria-valuemax="' + m + '" aria-valuenow="' + v + '"' +
        (this.has('label') ? ' aria-label="' + esc(this.a('label')) + '"' : '') + ' style="--v:' + pct.toFixed(2) + '%"></div>');
    }
  });

  /* ═══ orr-filetree ═══
     files='[{"path":"src/a.ts","status":"M","add":3,"del":1}]'  selected="src/a.ts"  flat
     mode="tree|flat" = the ADE changes list (diff-file-list): header "<heading> . N", totals, Tree|Flat pills
     (orr-change {mode}), state badges, folder aggregates, inline dir in flat rows. Without `mode`: the quiet tree.
     Keys (focus inside the tree): ↑ ↓ move · ← collapse / parent · → expand · Enter/Space open · Home/End. */
  def('orr-filetree', class extends OrrElement {
    static attrs = ['files', 'selected', 'flat', 'label', 'mode', 'heading', 'nohead'];
    static css = ':host{display:block;min-width:0}';
    constructor() { super(); this._collapsed = new Set(); this._focus = null; }
    rows() {
      const files = parseJSON(this.a('files'), []);
      if (this.has('flat') || this.a('mode') === 'flat') return files.map((f) => ({ kind: 'file', path: f.path, name: f.path, depth: 0, f }));
      const root = { dirs: new Map(), files: [] };
      files.forEach((f) => {
        const parts = String(f.path).split('/'); let node = root;
        parts.slice(0, -1).forEach((p, i) => {
          if (!node.dirs.has(p)) node.dirs.set(p, { name: p, path: parts.slice(0, i + 1).join('/'), dirs: new Map(), files: [] });
          node = node.dirs.get(p);
        });
        node.files.push({ name: parts[parts.length - 1], f });
      });
      const out = [];
      const walk = (node, depth) => {
        Array.from(node.dirs.values()).sort((a, b) => a.name.localeCompare(b.name)).forEach((d) => {
          // collapse single-child chains: a/b/c
          let dd = d, name = d.name;
          while (dd.files.length === 0 && dd.dirs.size === 1) { dd = dd.dirs.values().next().value; name += '/' + dd.name; }
          const all = []; (function col(n) { all.push(...n.files.map((x) => x.f)); n.dirs.forEach(col); })(dd);
          const sts = new Set(all.map((x) => (x.status == null ? 'M' : x.status)));
          out.push({ kind: 'dir', path: dd.path, name, depth, add: all.reduce((t, x) => t + (+x.add || 0), 0), del: all.reduce((t, x) => t + (+x.del || 0), 0), state: sts.size === 1 ? [...sts][0] : '' });
          if (!this._collapsed.has(dd.path)) walk(dd, depth + 1);
        });
        node.files.sort((a, b) => a.name.localeCompare(b.name)).forEach((x) => out.push({ kind: 'file', path: x.f.path, name: x.name, depth, f: x.f }));
      };
      walk(root, 0);
      return out;
    }
    render() {
      const rows = this.rows(); this._rows = rows;
      const sel = this.a('selected');
      if (this._focus == null || !rows.some((r) => r.path === this._focus)) this._focus = sel || (rows[0] && rows[0].path);
      if (this.has('mode')) return this.renderChanges(rows, sel);
      if (!rows.length) { this.html('<div class="o-tree"><div class="o-tree__empty"><slot name="empty">No changed files</slot></div></div>'); return; }
      const h = rows.map((r) => {
        const isDir = r.kind === 'dir', f = r.f || {};
        const st = f.status || '';
        return '<div class="o-tree__row' + (isDir ? ' o-tree__dir' : '') + '" role="treeitem" data-path="' + esc(r.path) + '" style="--indent:' + r.depth + '"' +
          (isDir ? ' aria-expanded="' + !this._collapsed.has(r.path) + '"' : ' aria-selected="' + (r.path === sel) + '" data-status="' + esc(st) + '"') +
          (r.path === this._focus ? ' data-focus' : '') + ' aria-level="' + (r.depth + 1) + '">' +
          (isDir ? svgIcon('chevron-down', 'xs', 'o-tree__chev') + svgIcon('folder', 'sm', 'o-tree__ico') : '<span style="width:12px;flex-shrink:0"></span>' + svgIcon('file', 'sm', 'o-tree__ico')) +
          '<span class="o-tree__name" title="' + esc(r.path) + '">' + esc(f.from ? f.from + ' → ' + r.name : r.name) + '</span>' +
          (isDir ? '' : (f.add != null ? '<span class="o-tree__add">+' + esc(f.add) + '</span>' : '') + (f.del != null ? '<span class="o-tree__del">−' + esc(f.del) + '</span>' : '') +
            '<span class="o-tree__status" data-status="' + esc(st) + '">' + esc(st) + '</span>') + '</div>';
      }).join('');
      const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.classList.contains('o-tree');
      this.html('<div class="o-tree" data-tree role="tree" tabindex="0" aria-label="' + esc(this.a('label', 'Changed files')) + '">' + h + '</div>');
      const tree = this.$('.o-tree');
      tree.addEventListener('click', (e) => {
        const row = e.target.closest('.o-tree__row'); if (!row) return;
        this._focus = row.dataset.path;
        this.activate(row.dataset.path, true);
      });
      tree.addEventListener('keydown', (e) => this.key(e));
      if (hadFocus) tree.focus();
    }
    renderChanges(rows, sel) {
      const files = parseJSON(this.a('files'), []);
      const flat = this.a('mode') === 'flat';
      const addDel = (a, d) => '<span class="o-addel">' + (a > 0 ? '<span class="o-addel__add">+' + a + '</span>' : '') + (d > 0 ? '<span class="o-addel__del">−' + d + '</span>' : '') + '</span>';
      const badge = (st) => st ? '<span class="o-state" data-state="' + esc(st) + '" title="' + esc({ A: 'Added', M: 'Modified', D: 'Deleted', R: 'Renamed' }[st] || st) + '">' + esc(st) + '</span>' : '';
      const totA = files.reduce((t, f) => t + (+f.add || 0), 0), totD = files.reduce((t, f) => t + (+f.del || 0), 0);
      const body = !files.length ? '<div class="o-changes__empty"><slot name="empty">No changes</slot></div>' : rows.map((r) => {
        const f = r.f || {};
        const common = ' data-path="' + esc(r.path) + '"' + (r.path === this._focus ? ' data-focus' : '');
        if (r.kind === 'dir') {
          const open = !this._collapsed.has(r.path);
          return '<div class="o-changes__row o-changes__row--dir' + (r.state === 'D' ? ' o-changes__row--gone' : '') + '" role="treeitem" aria-expanded="' + open + '" aria-level="' + (r.depth + 1) + '"' + common + ' style="padding-left:' + (8 + r.depth * 13) + 'px">' +
            svgIcon(open ? 'chevron-down' : 'chevron-right', 'sm', 'o-changes__ico') + svgIcon(open ? 'folder-open' : 'folder', 'sm', 'o-changes__ico') +
            '<span class="o-changes__dname">' + esc(r.name) + '</span>' + badge(r.state) + '<span class="o-changes__counts">' + addDel(r.add, r.del) + '</span></div>';
        }
        const st = f.status == null ? 'M' : f.status;  // "" = unchanged: a file listed for browsing
        const slash = String(f.path).lastIndexOf('/');
        const name = flat ? String(f.path).slice(slash + 1) : r.name, dir = slash > 0 ? String(f.path).slice(0, slash) : '';
        return '<div class="o-changes__row' + (st ? '' : ' o-changes__row--clean') + '" role="treeitem" aria-selected="' + (r.path === sel) + '" aria-level="' + (r.depth + 1) + '"' + common + (flat ? '' : ' style="padding-left:' + (12 + r.depth * 13) + 'px"') + '>' +
          (st ? badge(st) : '<span class="o-state o-state--none" aria-hidden="true"></span>') + '<span class="o-changes__name" title="' + esc(f.path) + '">' + esc(name) + '</span>' +
          (flat ? (st === 'R' && f.from ? '<span class="o-changes__dir o-changes__dir--from">← ' + esc(f.from) + '</span>' : dir ? '<span class="o-changes__dir">' + esc(dir) + '</span>' : '') : '') +
          '<span class="o-changes__counts">' + addDel(+f.add || 0, +f.del || 0) + '</span></div>';
      }).join('');
      const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.hasAttribute('data-tree');
      this.html('<div class="o-changes">' + (this.has('nohead') ? '' : '<div class="o-changes__head"><span class="o-changes__title">' + esc(this.a('heading', 'Changed')) + ' · ' + files.length + '</span>' + addDel(totA, totD) +
        '<div class="o-seg o-seg--xs" role="tablist" aria-label="File list layout" style="margin-left:auto">' +
        '<button type="button" class="o-seg__opt" role="tab" data-mode="tree" title="Tree view" aria-label="Tree view" aria-selected="' + !flat + '">' + svgIcon('git-branch', 'sm') + '</button>' +
        '<button type="button" class="o-seg__opt" role="tab" data-mode="flat" title="Flat view" aria-label="Flat view" aria-selected="' + flat + '">' + svgIcon('menu', 'sm') + '</button></div></div>') +
        '<div class="o-changes__list" data-tree role="tree" tabindex="0" aria-label="' + esc(this.a('label', 'Changed files')) + '">' + body + '</div></div>');
      this.$$('[data-mode]').forEach((b) => b.addEventListener('click', () => {
        const m = b.dataset.mode; if (m === this.a('mode')) return;
        if (emit(this, 'orr-change', { mode: m, value: m })) this.setAttribute('mode', m);
      }));
      const list = this.$('[data-tree]');
      list.addEventListener('click', (e) => { const row = e.target.closest('[data-path]'); if (!row) return; this._focus = row.dataset.path; this.activate(row.dataset.path, true); });
      list.addEventListener('keydown', (e) => this.key(e));
      if (hadFocus) list.focus();
    }
    focusList() { const t = this.$('[data-tree]'); if (t) t.focus(); }
    activate(path, viaClick) {
      const r = this._rows.find((x) => x.path === path); if (!r) return;
      if (r.kind === 'dir') { this._collapsed.has(path) ? this._collapsed.delete(path) : this._collapsed.add(path); this.render(); this.focusList(); return; }
      if (emit(this, 'orr-select', { path, value: path })) this.setAttribute('selected', path);
      if (viaClick) this.focusList();
    }
    key(e) {
      const rows = this._rows; let i = rows.findIndex((r) => r.path === this._focus); const r = rows[i];
      const go = (j) => { if (j < 0 || j >= rows.length) return; this._focus = rows[j].path; this.render(); this.focusList(); const el = this.$('[data-focus]'); if (el) el.scrollIntoView({ block: 'nearest' }); };
      switch (e.key) {
        case 'ArrowDown': e.preventDefault(); go(i + 1); break;
        case 'ArrowUp': e.preventDefault(); go(i - 1); break;
        case 'Home': e.preventDefault(); go(0); break;
        case 'End': e.preventDefault(); go(rows.length - 1); break;
        case 'ArrowRight': e.preventDefault(); if (r && r.kind === 'dir' && this._collapsed.has(r.path)) this.activate(r.path); else go(i + 1); break;
        case 'ArrowLeft': e.preventDefault();
          if (r && r.kind === 'dir' && !this._collapsed.has(r.path)) this.activate(r.path);
          else { for (let j = i - 1; j >= 0; j--) if (rows[j].kind === 'dir' && rows[j].depth < r.depth) { go(j); break; } }
          break;
        case 'Enter': case ' ': e.preventDefault(); if (r) this.activate(r.path); break;
      }
    }
  });

  /* ═══ orr-diff ═══
     lines='[{"t":"hunk","text":"@@ -1,4 +1,5 @@"},{"t":"ctx","a":1,"b":1,"text":"…"},{"t":"del","a":2,"text":"…"},{"t":"add","b":2,"text":"…"}]'
     or a slotted <pre> holding unified diff text.  mode="unified|split"  whole (no folding)  file="path"
     Keys (focus inside): n / j next change · p / k previous change · Enter on a fold expands it. Click a line → orr-select {line}. */
  function parseUnified(txt) {
    const out = []; let a = 0, b = 0, file = '';
    txt.replace(/\r/g, '').split('\n').forEach((l) => {
      if (l.startsWith('+++ ')) { file = l.slice(4).replace(/^b\//, ''); return; }
      if (l.startsWith('--- ') || l.startsWith('diff ') || l.startsWith('index ')) return;
      const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(l);
      if (m) { a = +m[1]; b = +m[2]; out.push({ t: 'hunk', text: l }); return; }
      if (l.startsWith('+')) out.push({ t: 'add', b: b++, text: l.slice(1) });
      else if (l.startsWith('-')) out.push({ t: 'del', a: a++, text: l.slice(1) });
      else if (l.startsWith('\\')) return;
      else if (out.length || l) out.push({ t: 'ctx', a: a++, b: b++, text: l.startsWith(' ') ? l.slice(1) : l });
    });
    while (out.length && out[out.length - 1].t === 'ctx' && !out[out.length - 1].text) out.pop();
    return { lines: out, file };
  }
  def('orr-diff', class extends OrrElement {
    static attrs = ['lines', 'mode', 'whole', 'file', 'context', 'lang', 'nonum'];
    static watchChildren = true;
    static css = ':host{display:block;min-width:0}::slotted(pre){display:none}.o-diff{max-height:inherit;height:100%}';
    constructor() { super(); this._open = new Set(); this._cur = -1; }
    data() {
      if (this.has('lines')) return { lines: parseJSON(this.a('lines'), []), file: this.a('file') };
      const pre = this.querySelector('pre');
      const p = parseUnified(pre ? pre.textContent : this.textContent);
      return { lines: p.lines, file: this.a('file') || p.file };
    }
    blocks(lines) {
      // fold long ctx runs unless `whole`
      const ctxN = parseInt(this.a('context', '3'), 10);
      if (this.has('whole')) return lines.map((l, i) => ({ l, i }));
      const out = []; let i = 0;
      while (i < lines.length) {
        if (lines[i].t !== 'ctx') { out.push({ l: lines[i], i }); i++; continue; }
        let j = i; while (j < lines.length && lines[j].t === 'ctx') j++;
        const run = j - i, startEdge = i === 0 || lines[i - 1].t === 'hunk', endEdge = j === lines.length;
        const keepHead = startEdge ? 0 : ctxN, keepTail = endEdge ? 0 : ctxN;
        if (run > keepHead + keepTail + 2 && !this._open.has(i)) {
          for (let k = i; k < i + keepHead; k++) out.push({ l: lines[k], i: k });
          out.push({ fold: i, n: run - keepHead - keepTail });
          for (let k = j - keepTail; k < j; k++) out.push({ l: lines[k], i: k });
        } else for (let k = i; k < j; k++) out.push({ l: lines[k], i: k });
        i = j;
      }
      return out;
    }
    render() {
      const { lines, file } = this.data();
      this._lines = lines;
      const lg = OrrSyntax.lang(this.a('lang') || file);
      const T = (t) => lg ? OrrSyntax.lineHtml(OrrSyntax.tokenize(t, lg)[0] || []) : esc(t);
      const split = this.a('mode') === 'split';
      const nonum = !split && this.has('nonum');
      const sign = { add: '+', del: '−', ctx: ' ', hunk: '' };
      const cur = this._cur;
      let body = '';
      const fold = (b) => '<button type="button" class="o-diff__fold" data-fold="' + b.fold + '">' + svgIcon('chevron-down', 'xs') + ' ' + b.n + ' unchanged lines</button>';
      const blocks = this.blocks(lines);
      if (!split) {
        body = blocks.map((b) => {
          if (b.fold != null) return fold(b);
          const l = b.l;
          if (l.t === 'hunk') return '<div class="o-diff__line o-diff__line--hunk" data-i="' + b.i + '">' + (nonum ? '' : '<span class="o-diff__num"></span><span class="o-diff__num"></span>') + '<span class="o-diff__sign"></span><span class="o-diff__text">' + esc(l.text) + '</span></div>';
          return '<div class="o-diff__line o-diff__line--' + l.t + '" data-i="' + b.i + '"' + (b.i === cur ? ' data-current="1"' : '') + '>' + (nonum ? '' : '<span class="o-diff__num">' + (l.a != null && l.t !== 'add' ? l.a : '') + '</span><span class="o-diff__num">' + (l.b != null && l.t !== 'del' ? l.b : '') + '</span>') + '<span class="o-diff__sign">' + sign[l.t] + '</span><span class="o-diff__text">' + T(l.text) + '</span></div>';
        }).join('');
      } else {
        let k = 0;
        while (k < blocks.length) {
          const b = blocks[k];
          if (b.fold != null) { body += fold(b); k++; continue; }
          if (b.l.t === 'hunk') { body += '<div class="o-diff__line o-diff__line--hunk" style="grid-template-columns:1fr"><span class="o-diff__text" style="padding-left:12px">' + esc(b.l.text) + '</span></div>'; k++; continue; }
          if (b.l.t === 'ctx') {
            const l = b.l;
            body += '<div class="o-diff__line o-diff__line--ctx" data-i="' + b.i + '"><span class="o-diff__num">' + l.a + '</span><span class="o-diff__sign"></span><span class="o-diff__text">' + T(l.text) + '</span><span class="o-diff__num">' + l.b + '</span><span class="o-diff__sign"></span><span class="o-diff__text">' + T(l.text) + '</span></div>';
            k++; continue;
          }
          const dels = [], adds = [];
          while (k < blocks.length && blocks[k].l && blocks[k].l.t === 'del') dels.push(blocks[k++]);
          while (k < blocks.length && blocks[k].l && blocks[k].l.t === 'add') adds.push(blocks[k++]);
          for (let r = 0; r < Math.max(dels.length, adds.length); r++) {
            const d = dels[r], a = adds[r];
            const idx = (d || a).i;
            const side = (x, t) => x ? '<span class="o-diff__num o-diff__cell--' + t + '">' + (t === 'del' ? x.l.a : x.l.b) + '</span><span class="o-diff__sign o-diff__cell--' + t + '">' + sign[t] + '</span><span class="o-diff__text o-diff__cell--' + t + '">' + T(x.l.text) + '</span>'
              : '<span class="o-diff__num o-diff__cell--empty"></span><span class="o-diff__sign o-diff__cell--empty"></span><span class="o-diff__text o-diff__cell--empty"></span>';
            body += '<div class="o-diff__line" data-i="' + idx + '"' + ((d && d.i === cur) || (a && a.i === cur) ? ' data-current="1"' : '') + '>' + side(d, 'del') + side(a, 'add') + '</div>';
          }
        }
      }
      const hadFocus = this.shadowRoot.activeElement && this.shadowRoot.activeElement.classList.contains('o-diff');
      const nAdd = lines.filter((l) => l.t === 'add').length, nDel = lines.filter((l) => l.t === 'del').length;
      this.html('<slot></slot><div class="o-diff' + (split ? ' o-diff--split' : '') + (nonum ? ' o-diff--nonum' : '') + (lg ? ' o-diff--syn' : '') + '" tabindex="0" role="region" aria-label="' + esc('Diff ' + (file || '')) + '">' +
        (file ? '<div class="o-diff__file">' + svgIcon('file', 'sm') + '<span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis">' + esc(file) + '</span><span class="o-tree__add">+' + nAdd + '</span><span class="o-tree__del">−' + nDel + '</span></div>' : '') +
        (lines.length ? body : '<div class="o-diff__fold" style="cursor:default">No changes</div>') + '</div>');
      const box = this.$('.o-diff');
      box.addEventListener('click', (e) => {
        const f = e.target.closest('[data-fold]');
        if (f) { this._open.add(+f.dataset.fold); this.render(); this.$('.o-diff').focus(); return; }
        const row = e.target.closest('.o-diff__line[data-i]');
        if (row) { const l = this._lines[+row.dataset.i]; emit(this, 'orr-select', { line: l, index: +row.dataset.i, value: l && (l.b != null ? l.b : l.a) }); }
      });
      box.addEventListener('keydown', (e) => this.key(e));
      if (hadFocus) box.focus();
    }
    key(e) {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const k = e.key;
      if (k === 'Enter') { const f = this.shadowRoot.activeElement; if (f && f.dataset && f.dataset.fold != null) { e.preventDefault(); f.click(); } return; }
      const next = k === 'n' || k === 'j', prev = k === 'p' || k === 'k';
      if (!next && !prev) return;
      e.preventDefault();
      const starts = [];
      this._lines.forEach((l, i) => { if ((l.t === 'add' || l.t === 'del') && !(i > 0 && (this._lines[i - 1].t === 'add' || this._lines[i - 1].t === 'del'))) starts.push(i); });
      if (!starts.length) return;
      let target;
      if (next) target = starts.find((s) => s > this._cur); else target = [...starts].reverse().find((s) => s < this._cur);
      if (target == null) target = next ? starts[0] : starts[starts.length - 1];
      this._cur = target;
      this.render(); this.$('.o-diff').focus();
      const el = this.$('[data-current="1"]'); if (el) el.scrollIntoView({ block: 'center' });
      emit(this, 'orr-change', { value: target });
    }
  });

  /* ═══ orr-code ═══ read-only file view. Text child; `start` first line number; `highlight="3,5-7"`; `nonum`. */
  def('orr-code', class extends OrrElement {
    static attrs = ['lang', 'start', 'highlight', 'nonum', 'flat'];
    static watchChildren = true;
    static css = ':host{display:block;min-width:0}';
    render() {
      const pre = this.querySelector('pre, code');
      const txt = (pre ? pre.textContent : this.textContent).replace(/\r/g, '').replace(/^\n/, '').replace(/\n\s*$/, '');
      const start = parseInt(this.a('start', '1'), 10) || 1;
      const hl = new Set();
      this.a('highlight').split(',').forEach((p) => { const m = /^(\d+)(?:-(\d+))?$/.exec(p.trim()); if (m) for (let i = +m[1]; i <= +(m[2] || m[1]); i++) hl.add(i); });
      const nonum = this.has('nonum');
      const lg = OrrSyntax.lang(this.a('lang'));
      const synLines = lg ? OrrSyntax.tokenize(txt, lg).map(OrrSyntax.lineHtml) : txt.split('\n').map((l) => esc(l));
      const rows = txt.split('\n').map((l, i) => '<div class="o-code__line"' + (hl.has(start + i) ? ' data-current="1"' : '') + '>' + (nonum ? '' : '<span class="o-code__num">' + (start + i) + '</span>') + '<span style="padding-left:12px">' + (synLines[i] || ' ') + '</span></div>').join('');
      this.html('<div class="o-code' + (this.has('flat') ? ' o-code--flat' : '') + '" role="region" tabindex="0" aria-label="' + esc((this.a('lang') || 'code') + ' file') + '" data-lang="' + esc(this.a('lang')) + '">' + rows + '</div>');
    }
  });

  /* ═══ orr-terminal ═══ slotted lines (block children; .o-term__line--err/warn/sys/ok); `prompt` + `cursor` add a live input line */
  def('orr-terminal', class extends OrrElement {
    static attrs = ['prompt', 'cursor', 'flat', 'label'];
    static css = ':host{display:block;min-width:0}';
    render() {
      this.html('<div class="o-term' + (this.has('flat') ? ' o-term--flat' : '') + '" role="log" aria-label="' + esc(this.a('label', 'Terminal')) + '"><slot></slot>' +
        (this.has('prompt') || this.has('cursor') ? '<div class="o-term__input"><span class="o-term__prompt">' + esc(this.a('prompt', '$')) + '</span><slot name="input"></slot>' + (this.has('cursor') ? '<span class="o-term__cursor"></span>' : '') + '</div>' : '') + '</div>');
    }
  });

  /* ═══ orr-composer ═══ Enter sends (orr-submit {value}), Shift+Enter = newline; `busy` swaps Send for Stop (orr-stop). Slots: tools, meta. */
  def('orr-composer', class extends OrrElement {
    static attrs = ['busy', 'placeholder', 'value', 'disabled'];
    static focus = true;
    static css = ':host{display:block;min-width:0}';
    get value() { const t = this.$('textarea'); return t ? t.value : this.a('value'); }
    set value(v) { this.setAttribute('value', v); }
    attrChanged(n, v) {
      if (n === 'value') { const t = this.$('textarea'); if (t && t.value !== (v || '')) t.value = v || ''; return true; }
      if (n === 'busy') { this.paintBusy(); return true; }
      return false;
    }
    paintBusy() {
      const busy = this.has('busy');
      const box = this.$('.o-composer'); if (!box) return;
      box.setAttribute('aria-busy', String(busy));
      this.$('[data-send]').hidden = busy; this.$('[data-stop]').hidden = !busy;
    }
    render() {
      this.html('<div class="o-composer"><textarea class="o-composer__input" rows="2" aria-label="Message" placeholder="' + esc(this.a('placeholder', 'Ask, or type / for commands')) + '"' + (this.has('disabled') ? ' disabled' : '') + '>' + esc(this.a('value')) + '</textarea>' +
        '<div class="o-composer__bar"><slot name="tools"></slot><span class="o-composer__spacer"></span><slot name="meta"></slot>' +
        '<button class="o-btn o-btn--sm" type="button" data-send aria-label="Send">' + svgIcon('send', 'sm') + 'Send</button>' +
        '<button class="o-btn o-btn--outline o-btn--sm" type="button" data-stop aria-label="Stop">' + svgIcon('stop', 'sm') + 'Stop</button></div></div>');
      const t = this.$('textarea');
      const send = () => { const v = t.value; if (!v.trim() || this.has('busy')) return; if (emit(this, 'orr-submit', { value: v })) { t.value = ''; emit(this, 'orr-change', { value: '' }); } };
      t.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); }
        if (e.key === 'Escape' && this.has('busy')) { e.preventDefault(); emit(this, 'orr-stop', {}); }
      });
      t.addEventListener('input', () => { t.style.height = 'auto'; t.style.height = Math.min(t.scrollHeight, 240) + 'px'; emit(this, 'orr-change', { value: t.value }); });
      this.$('[data-send]').addEventListener('click', send);
      this.$('[data-stop]').addEventListener('click', () => emit(this, 'orr-stop', {}));
      this.paintBusy();
    }
  });

  /* ═══ orr-message ═══ kind = user | agent | tool | system */
  def('orr-message', class extends OrrElement {
    static attrs = ['kind', 'author', 'time', 'tone'];
    static css = ':host{display:flex;flex-direction:column;min-width:0}:host([kind="user"]){align-items:flex-end}:host([kind="system"]){align-items:center}';
    render() {
      const k = this.a('kind', 'agent');
      const head = (this.has('author') || this.has('time')) && k !== 'system';
      const who = this.a('author');
      this.html('<article class="o-msg o-msg--' + esc(k) + '">' +
        (head ? '<header class="o-msg__head">' + (k === 'agent' && who ? '<span class="o-avatar o-avatar--sm o-avatar--sq o-avatar--1" aria-hidden="true">' + esc(who[0]) + '</span>' : '') +
          (who ? '<span class="o-msg__author">' + esc(who) + '</span>' : '') + (this.has('time') ? '<span class="o-msg__time">' + esc(this.a('time')) + '</span>' : '') + '</header>' : '') +
        '<div class="o-msg__body">' + (k === 'system' ? svgIcon('info', 'xs') : '') + '<slot></slot></div></article>');
    }
  });

  /* ═══ orr-tool-call ═══ name, state (running|ok|error), arg, time, open; default slot = output */
  def('orr-tool-call', class extends OrrElement {
    static attrs = ['name', 'state', 'arg', 'time', 'open', 'compact', 'meta'];
    static focus = true;
    static css = ':host{display:block;min-width:0}';
    render() {
      const st = this.a('state', 'running'), open = this.has('open');
      if (this.has('compact')) {
        const dot = st === 'running' ? 'running' : st === 'error' ? 'blocked' : 'done';
        this.html('<div class="o-tool o-tool--row" data-state="' + esc(st) + '"' + (open ? ' data-open' : '') + '>' +
          '<button type="button" class="o-tool__head" aria-expanded="' + open + '"><span class="o-dot o-dot--sm o-dot--' + dot + (st === 'running' ? ' o-dot--pulse' : '') + '" aria-label="' + esc(st) + '"></span>' +
          '<span class="o-tool__name">' + esc(this.a('name')) + '</span><span class="o-tool__arg">' + esc(this.a('arg')) + '</span>' +
          (this.has('meta') ? '<span class="o-tool__meta">' + esc(this.a('meta')) + '</span>' : '') +
          (this.has('time') ? '<span class="o-tool__meta">' + esc(this.a('time')) + '</span>' : '') + svgIcon('chevron-right', 'xs', 'o-tool__chev') + '</button>' +
          '<div class="o-tool__body"' + (open ? '' : ' hidden') + '><slot></slot></div></div>');
        this.$('.o-tool__head').addEventListener('click', () => { this.toggleAttribute('open'); emit(this, 'orr-change', { value: this.has('open') }); });
        return;
      }
      const ico = st === 'running' ? '<span class="o-spin o-spin--sm"></span>' : svgIcon(st === 'error' ? 'x-circle' : 'check-circle', 'sm');
      this.html('<div class="o-tool" data-state="' + esc(st) + '"' + (open ? ' data-open' : '') + '>' +
        '<button type="button" class="o-tool__head" aria-expanded="' + open + '">' + svgIcon('chevron-right', 'xs', 'o-tool__chev') + '<span class="o-tool__state" aria-label="' + esc(st) + '">' + ico + '</span>' +
        '<span class="o-tool__name">' + esc(this.a('name')) + '</span><span class="o-tool__arg">' + esc(this.a('arg')) + '</span>' +
        (this.has('time') ? '<span class="meta" style="color:var(--ink-4);font-variant-numeric:tabular-nums">' + esc(this.a('time')) + '</span>' : '') + '</button>' +
        '<div class="o-tool__body"' + (open ? '' : ' hidden') + '><slot></slot></div></div>');
      this.$('.o-tool__head').addEventListener('click', () => { this.toggleAttribute('open'); emit(this, 'orr-change', { value: this.has('open') }); });
    }
  });

  /* ═══ orr-consent ═══ command, rule, age, heading. Buttons Allow once / Always / Deny; keys y / a / n (Esc = deny) while focus is inside.
     orr-select {value: "once" | "always" | "deny"}; sets `decided`. */
  def('orr-consent', class extends OrrElement {
    static attrs = ['command', 'rule', 'age', 'heading', 'decided', 'tool'];
    static focus = true;
    static css = ':host{display:block;min-width:0}';
    mounted() {
      this.addEventListener('keydown', (e) => {
        if (this.has('decided') || e.ctrlKey || e.metaKey || e.altKey) return;
        const k = e.key.toLowerCase();
        const v = k === 'y' ? 'once' : k === 'a' ? 'always' : (k === 'n' || k === 'escape') ? 'deny' : null;
        if (v) { e.preventDefault(); this.decide(v); }
      });
    }
    decide(v) { if (emit(this, 'orr-select', { value: v })) this.setAttribute('decided', v); }
    render() {
      const d = this.a('decided');
      const lab = { once: 'Allowed once', always: 'Always allowed', deny: 'Denied' };
      this.html('<section class="o-consent" role="group" aria-label="Permission request">' +
        '<div class="o-consent__head">' + svgIcon('shield', 'md') + '<span>' + esc(this.a('heading', 'Run this command?')) + '</span>' +
        (this.has('tool') ? '<span class="o-badge o-badge--neutral">' + esc(this.a('tool')) + '</span>' : '') +
        (this.has('age') ? '<span class="o-consent__age">' + esc(this.a('age')) + '</span>' : '') + '</div>' +
        '<div class="o-consent__cmd">' + esc(this.a('command')) + '</div>' +
        (this.has('rule') ? '<div class="o-consent__rule">Always adds the rule <code>' + esc(this.a('rule')) + '</code></div>' : '') +
        '<slot></slot>' +
        (d ? '<div class="o-consent__actions"><span class="o-pill o-pill--' + (d === 'deny' ? 'blocked' : 'done') + '">' + esc(lab[d] || d) + '</span></div>' :
          '<div class="o-consent__actions">' +
          '<button class="o-btn" type="button" data-v="once">Allow once<span class="o-kbd"><kbd class="o-kbd__key">Y</kbd></span></button>' +
          '<button class="o-btn o-btn--outline" type="button" data-v="always">Always<span class="o-kbd"><kbd class="o-kbd__key">A</kbd></span></button>' +
          '<button class="o-btn o-btn--ghost" type="button" data-v="deny">Deny<span class="o-kbd"><kbd class="o-kbd__key">N</kbd></span></button></div>') + '</section>');
      this.$$('[data-v]').forEach((b) => b.addEventListener('click', () => this.decide(b.dataset.v)));
    }
  });

  /* ═══ orr-statusbar ═══ default slot left, `right` slot right */
  def('orr-statusbar', class extends OrrElement {
    static css = ':host{display:block}';
    render() { this.html('<footer class="o-status" role="status"><slot></slot><span class="o-status__spacer"></span><slot name="right"></slot></footer>'); }
  });

  /* ═══ orr-cmd-palette / orr-cmd-item ═══ open, placeholder, inline (no scrim). Type to filter, ↑↓ move, Enter run, Esc close. */
  def('orr-cmd-palette', class extends OrrElement {
    static attrs = ['open', 'placeholder', 'inline'];
    static focus = true;
    static watchChildren = true;
    static css = ':host{display:contents}.o-scrim--local{position:absolute}:host([inline]) .o-palette{animation:none}';
    childrenChanged() { const i = this.$('input'); if (i) this.filter(i.value); }
    items() { return Array.from(this.querySelectorAll('orr-cmd-item')); }
    visible() { return this.items().filter((i) => !i.hidden); }
    setActive(it) { this._activeEl = it || null; refreshKids(this, 'orr-cmd-item'); if (it) { const list = this.$('.o-palette__list'); if (list) { const r = it.getBoundingClientRect(), lr = list.getBoundingClientRect(); if (r.top < lr.top) list.scrollTop -= lr.top - r.top; else if (r.bottom > lr.bottom) list.scrollTop += r.bottom - lr.bottom; } } }
    close() { if (emit(this, 'orr-close', {})) this.removeAttribute('open'); }
    run(it) { if (!it) return; if (emit(this, 'orr-select', { value: it.getAttribute('value') || it.textContent.trim() }) && !this.has('inline')) this.close(); }
    filter(q) {
      q = q.trim().toLowerCase();
      this.items().forEach((i) => { i.hidden = !!q && !(i.textContent + ' ' + (i.getAttribute('group') || '') + ' ' + (i.getAttribute('sub') || '')).toLowerCase().includes(q); });
      const v = this.visible(); this.setActive(v[0]);
      this.$('.o-palette__empty').hidden = v.length > 0;
    }
    render() {
      if (!this.has('open')) { this.html(''); return; }
      const local = this.has('inline') || this.closest('.o-sheet-host');
      const pal = '<div class="o-palette" role="dialog" aria-modal="' + !this.has('inline') + '" aria-label="Command palette">' +
        '<div class="o-palette__input">' + svgIcon('search', 'sm') + '<input type="text" role="combobox" aria-expanded="true" aria-label="Search commands" placeholder="' + esc(this.a('placeholder', 'Type a command or search')) + '"></div>' +
        '<div class="o-palette__list" role="listbox"><slot></slot><div class="o-palette__empty" hidden>No matching commands</div></div>' +
        '<div class="o-palette__foot"><span><span class="o-kbd"><kbd class="o-kbd__key">↑</kbd><kbd class="o-kbd__key">↓</kbd></span> move</span><span><span class="o-kbd"><kbd class="o-kbd__key">Enter</kbd></span> run</span><span><span class="o-kbd"><kbd class="o-kbd__key">Esc</kbd></span> close</span></div></div>';
      this.html(this.has('inline') ? pal : '<div class="o-scrim o-scrim--palette' + (local ? ' o-scrim--local' : '') + '">' + pal + '</div>');
      const input = this.$('input');
      input.addEventListener('input', () => this.filter(input.value));
      input.addEventListener('keydown', (e) => {
        const v = this.visible(); const i = v.indexOf(this._activeEl);
        if (e.key === 'ArrowDown') { e.preventDefault(); this.setActive(v[(i + 1) % v.length]); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); this.setActive(v[(i - 1 + v.length) % v.length]); }
        else if (e.key === 'Enter') { e.preventDefault(); this.run(v[i]); }
        else if (e.key === 'Escape') { e.preventDefault(); this.close(); }
      });
      const scrim = this.$('.o-scrim');
      if (scrim) scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) this.close(); });
      this.addEventListener('click', this._click || (this._click = (e) => { const it = e.target.closest('orr-cmd-item'); if (it && this.contains(it)) this.run(it); }));
      this.filter('');
      if (!this.has('inline')) requestAnimationFrame(() => input.focus({ preventScroll: true }));
    }
  });
  def('orr-cmd-item', class extends OrrElement {
    static attrs = ['icon', 'group', 'sub', 'shortcut', 'active', 'value'];
    static css = ':host{display:block}';
    render() {
      const pal = this.parentElement && this.parentElement.closest('orr-cmd-palette');
      const on = this.has('active') || !!(pal && pal._activeEl === this);
      this.html('<button type="button" tabindex="-1" class="o-palette__item" role="option" aria-selected="' + on + '"' + (on ? ' data-active' : '') + '>' +
        (this.has('group') ? '<span class="o-palette__group">' + esc(this.a('group')) + '</span>' : '') + svgIcon(this.a('icon', 'chevron-right'), 'sm') +
        '<span class="o-palette__label"><slot></slot></span>' + (this.has('sub') ? '<span class="o-palette__sub">' + esc(this.a('sub')) + '</span>' : '') +
        (this.has('shortcut') ? '<span class="o-menu__key" style="padding-left:8px">' + esc(this.a('shortcut')) + '</span>' : '') + '</button>');
    }
  });

  /* ═══ orr-tabbar / orr-tabbar-item ═══ phone bottom tab bar (PhoneApp). `value` on the bar selects by value and the bar
     keeps it in step on click (orr-change {value}); without `value`, each item's own `selected` attribute rules (drive it
     from a hole; onClick on items works as on any element). ← → move between items. */
  def('orr-tabbar', class extends OrrElement {
    static attrs = ['value', 'label'];
    static css = ':host{display:block}';
    mounted() {
      this.addEventListener('click', (e) => {
        const it = e.target.closest('orr-tabbar-item');
        if (!it || !this.contains(it) || it.hasAttribute('disabled')) return;
        const v = it.getAttribute('value');
        if (this.has('value') && v != null && v !== this.a('value')) { this.setAttribute('value', v); emit(this, 'orr-change', { value: v }); }
      });
      this.addEventListener('keydown', (e) => groupKeys(this, 'orr-tabbar-item', e, true));
      this._mo2 = new MutationObserver(() => this.sync());
      this._mo2.observe(this, { childList: true });
    }
    unmounted() { if (this._mo2) this._mo2.disconnect(); }
    sync() {
      const kids = Array.from(this.querySelectorAll('orr-tabbar-item'));
      const box = this.$('.o-tabbar'); if (box) box.style.setProperty('--n', Math.max(1, kids.length));
      refreshKids(this, 'orr-tabbar-item');
    }
    render() {
      this.html('<nav class="o-tabbar" aria-label="' + esc(this.a('label', 'Sections')) + '"><slot></slot></nav>');
      this.sync();
    }
  });
  def('orr-tabbar-item', class extends OrrElement {
    static attrs = ['selected', 'icon', 'value', 'disabled', 'badge'];
    static focus = true;
    static css = ':host{display:block;min-width:0}';
    render() {
      const on = groupSelected(this, 'orr-tabbar', 'orr-tabbar-item', false);
      this.html('<button type="button" class="o-tabbar__item" style="width:100%"' + (on ? ' aria-selected="true" aria-current="page"' : ' aria-selected="false"') + (this.has('disabled') ? ' disabled' : '') + '>' +
        '<span class="o-tabbar__ico">' + svgIcon(this.a('icon', 'square'), 'lg') + (this.has('badge') ? '<span class="o-tabbar__badge">' + esc(this.a('badge')) + '</span>' : '') + '</span>' +
        '<span class="o-tabbar__label"><slot></slot></span></button>');
    }
  });

  // kit: the base class and helpers, so a separate file (system/sessions.js) can define elements the same way
  window.OrrerySystem = { icons: Object.keys(ICONS), version: '1.0.0', kit: { OrrElement: OrrElement, def: def, esc: esc, emit: emit, svgIcon: svgIcon } };
})();
