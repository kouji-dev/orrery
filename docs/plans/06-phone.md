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

- [ ] Chat component in the web app (reused from the ADE)
- [ ] PWA: manifest, icons, offline shell
- [ ] Web Push subscription per device; push on consent, failure and finished, for sessions the user is active in
- [ ] Phone layout: session list, chat, consent sheet
- [ ] A native app only if the PWA falls short (new decision first)

## Depends on

[03 · Orrery Cloud](03-cloud.md), [05 · ADE](05-ade.md).

## Done when

- The PWA, installed on a phone, gets a consent push from a fixture session on a relayed machine and
  answers it. The attached TUI shows the prompt settled.
- Checked at 360–430 px width, light and dark.
