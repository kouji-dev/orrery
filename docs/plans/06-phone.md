# 06 · Web chat and phone

## Target

The Orrery Cloud web app has the same chat as the ADE. Installed on a phone, it is a PWA that gets a
push when a session needs the user, and answers from the lock screen in two taps.

## Today

Nothing. The chat component comes from [`plans/05`](05-ade.md), and the push service from
[`plans/03`](03-cloud.md).

## New

- PWA manifest and service worker for the web app.
- Web Push: iOS 16.4+ for installed PWAs, and Android. A push carries no content; the app fetches the
  prompt through the relay.

## Work

- [x] Chat component in the web app (reused from the ADE) — `@getorrery/chat` over the relay WebSocket with a browser client token; late-join, send and consent verified against the real stack (`cloud/web/e2e/real-stack.spec.ts`)
- [x] PWA: manifest, icons, offline shell — built and served (`e2e/phone.spec.ts`), install prompt wired; offline checked on the built app (`e2e/offline.spec.ts`: cached shell + last session list + notice, reconnects without a reload; Chromium reports the manifest installable). The prompt itself is only seen on a real device (readiness entry 104)
- [ ] Web Push subscription per device; push on consent, failure and finished, for sessions the user is active in — subscription wired (`GET /push/vapid` → `PushManager.subscribe` → `POST /push/subscriptions`); push → notification → consent sheet verified in Chrome emulation over CDP; not received on a phone
- [x] Phone layout: session list, chat, consent sheet — Chrome device emulation (`e2e/phone.spec.ts`, `e2e/push.spec.ts`)
- [ ] A native app only if the PWA falls short (new decision first)

## Depends on

[03 · Orrery Cloud](03-cloud.md), [05 · ADE](05-ade.md).

## Done when

- The PWA, installed on a phone, gets a consent push from a fixture session on a relayed machine and
  answers it. The attached TUI shows the prompt settled.
- Checked at 360–430 px width, light and dark.
