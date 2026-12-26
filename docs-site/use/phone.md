---
title: Orrery on your phone
section: Use
order: 7.5
---

# Orrery on your phone

The phone app is Orrery Cloud's web app, installed from the browser. It tells you when a session needs you, lets you
answer, and lets you follow or start a session. There is nothing to download from a store. It works with the machines
you have joined ([Orrery Cloud and your machines](cloud.md)).

## Install it

Open your Orrery Cloud address in the phone's browser.

| Phone | Do |
|---|---|
| **iPhone, iPad** | Tap **Share**, then **Add to Home Screen**. Open Orrery from the Home Screen and sign in there. |
| **Android** | **Settings → Install**, or the browser's menu, then **Install app** or **Add to Home screen**. |

## Sign in

- **GitHub:** **Continue with GitHub**.
- **Email:** type your address. The mail holds a link and a code. In a browser, open the link in the one you asked
  from. **In the installed iPhone app, type the code**: a link in Mail opens Safari, which does not share its sign-in
  with the app.

You can paste the code in any case, with or without the dash. The link or the code works once, for 15 minutes.

| It says | Do |
|---|---|
| The code is wrong, already used or expired | Check that it is from the newest mail, or tap **Send another mail**. |
| Too many codes tried | Open the link in the mail instead, in the browser you asked from. In the installed iPhone app the link cannot help: use GitHub, or wait 15 minutes and ask for a new mail. |
| Open this link in the browser you started from | Type the code from the same mail in the app you asked from, or sign in to this browser with a new mail. |

## Notifications

**Settings → Notifications → Turn on**, then allow them. The phone gets a push when a session needs you, finishes or
fails. **Notify me when** and **Quiet hours** choose which; a
session that needs you comes through quiet hours.

Signing out turns them off for that phone.

## Answer a request

Tap the push: the session opens with the request in a sheet at the bottom. Choose an answer. Every other screen
attached to the session shows it settled, and the first answer wins.

## When the connection drops

- **In a session:** the app reconnects on its own for 90 seconds after a drop, and at once when the network or the app
  comes back. After that it shows why, with **Reconnect**. The conversation stays on screen and continues where it
  stopped. A message or an answer sent meanwhile goes out once it is connected again; leaving the session first drops it.
- **Offline:** the app opens and shows your last list of sessions, with its time. Sending a message and answering a
  request need a connection.

## Limits

- **A message that was on its way when the connection dropped** may or may not have arrived: the app says it got no reply.
  Check the conversation before sending it again.
- **Orrery's own sessions only.** Other agents on a machine, such as Claude Code or Codex, show in
  [Orrery Desktop](desktop.md).
- **iPhone and iPad:** notifications need iOS 16.4 or later and the app on the Home Screen. A browser tab gets none.
- **A code works only in the browser or app that asked for it.** Ask again after reinstalling the app.
- A push names the session, never what it asks: open it to read the request.
- A private window and a browser with no push service get no notifications.
- The offline list holds only what that phone loaded before; the first opening needs a connection.
- The app must be served over HTTPS to install and to get pushes. A server without a push key says so in Settings.
