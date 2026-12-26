# 0042 · The Cloud and universal images are scanned, and rebuilt every month

**Status.** accepted
**Date.** 2026-12-24
**Amends.** [0027](0027-repositories-and-builds.md) §2, for the schedule only: `cloud` and `universal-image` also run once a
month by themselves. `node-image` and `relay` still run only by hand, and nothing else in §2 moves.

## Context

- [0030](0030-pooled-tier-by-default-dedicated-machines-paid.md) §5 asks for the universal image and the Cloud image to be
  scanned in CI and rebuilt monthly before Cloud sells to anyone. Neither was: no workflow had a scan, and 0027 §2 lets the
  Cloud workflows run only by hand.
- An image nobody rebuilds keeps the holes of the day it was made: its Debian packages, its Node, its OpenSSL.

## Decision

1. **Monthly.** `cloud.yml` and `universal-image.yml` run on the 1st of the month, from `main`. Both still run by hand.
   No run, monthly or by hand, uses a layer cache, so the base and its packages are read again each time.
2. **Scanned before it is published.** `cloud.yml`, `universal-image.yml` and `node-image.yml` scan the image they built
   (Grype, `anchore/scan-action`, pinned by commit). A **critical** finding **with a fix available** fails the run, and the
   tags people pull stay on the last image that passed.
3. **A rebuild never deploys.** The server changes only when someone runs `pnpm deploy:cloud deploy <commit>` or the
   `cloud-deploy` workflow.

## Consequences

- A failed scan is a red run and GitHub's e-mail about it. The way out is to update what the finding names, then run the
  workflow again.
- The monthly Cloud image carries the commit it was built from. When that commit already had an image, its tag now names
  the newer build: deploying the same commit again is how the server takes the fixes. If that deploy fails there is no
  image to go back to by itself: `pnpm deploy:cloud rollback <an earlier commit>`.
- A run by hand takes as long as the monthly one: nothing is reused.
- Cost: two builds a month out of the free allowance of 0027. The universal image is the large one: several gigabytes in
  ghcr.io, which bills no container storage at the time of writing.

**Limits.**
- A critical finding without a fix, and everything below critical, does not stop a build. The run's log lists only what has a fix.
- The scan sees packages and libraries it knows. It does not test the code we wrote.
- The base is a month old at worst, and older if nobody deploys. An urgent fix is a run by hand.
- `relay` is not scanned: its image is one static program on distroless.
- GitHub starts a scheduled run late when it is busy, and stops it while the account is out of minutes.

## Open questions

- Whether `node-image` joins the schedule when the pooled tier opens: its pods copy `orrery` out of it.
