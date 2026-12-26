# Security

**Report a problem privately:** on this repository, open **Security → Report a vulnerability**. Please do not open a public issue.

Say what you did, what happened, the version (`orrery --version`, or Settings in Orrery Desktop) and your system. A small way to
reproduce it helps most. This is a small project: expect a first answer within a week, not within an hour.

## What gets fixes

The latest release of the harness and of Orrery Desktop. Older versions are not patched: update to the latest.

## Limits to know

- Orrery runs commands and extensions on your computer with your account's rights, inside the permissions you grant.
- Windows installers are not signed by a certificate yet, and Mac builds are not notarized.
- Orrery Cloud is not open to the public. [`docs/security.md`](docs/security.md) describes its defences and what is still open.
