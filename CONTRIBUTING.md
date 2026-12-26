# Contributing

Open an issue before a large change: most of the design is settled in [`harness/docs/decisions`](harness/docs/decisions) and
[`docs/decisions`](docs/decisions), and a change that goes against one needs a new decision first.

1. Install Rust, Node 22 and pnpm. `pnpm install`, then `pnpm orrery:build` and `pnpm orrery:dev` build and run Orrery against a
   separate home, never the one you use.
2. Read [`CLAUDE.md`](CLAUDE.md): the rules here hold for people and for coding agents.
3. Write a test for what you change, and run only the tests of what you touched.
4. Update the page in [`docs-site/`](docs-site) in the same change when a person can see the difference.
5. Open a pull request against `main`. Tests run by themselves, after a maintainer's approval if you are an outside contributor.

## Limits

- Never put a key, a token or a real person's data in a file, a test or a screenshot.
- Releases are made by the maintainers, on GitHub only.
- Contributions are under the repository's [MIT licence](LICENSE).
