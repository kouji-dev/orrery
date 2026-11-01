# Orrery platform docs

These docs are for the **platform**: every Orrery product, and how they fit together. Each product
keeps its own docs for its own internals:

| Docs | Covers |
|---|---|
| **`docs/`** (here) | The platform: target architecture, the parts, the order they are built in |
| [`harness/docs/`](../harness/docs/) | The harness runtime: kernel, extensions, the UI contract, the clients |
| [`ade/docs/`](../ade/docs/) | The desktop app's internals |

## Read in this order

1. [`vision.md`](vision.md): what the platform is, the parts, the rules every part keeps, and the decisions index.
2. [`architecture.md`](architecture.md): the target architecture: who talks to whom, and over what.
3. [`plans/`](plans/): one plan per part. Each gives the target, what is new, the remaining work, and when it is done.
4. [`decisions/`](decisions/): one file per settled question, in the same format as the harness's.
5. [`deployment.md`](deployment.md): how each part ships: the harness, the ADE, the sites and Cloud.

## Same rules as the harness docs

- **Docs before features.** Read the vision, the decisions involved and the part's plan before building.
- **Discussions end on paper.** A settled question becomes a decision, written in the same change that acts on it.
- **An accepted decision is never edited.** A newer one supersedes it.
- Platform decisions are numbered on their own. Write "platform decision 0002" when citing one from
  `harness/docs`, so it is not mistaken for harness decision 0002.

## Designs

Designs live in a Design canvas on claude.ai. They are synced into [`design/`](../design/) on request
(see its README).
