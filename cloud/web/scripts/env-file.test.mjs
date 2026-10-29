import { test } from "node:test";
import assert from "node:assert/strict";
import { fromEnvFile, parseEnv } from "./env-file.mjs";

const text = `# c\nGITHUB_CLIENT_ID=abc\nexport GITHUB_CLIENT_SECRET="s e"\nOTHER=1\nGITHUB_API_BASE=http://x # note\nGITHUB_OAUTH_BASE=\n`;

test("parses only the GitHub keys", () => {
  assert.deepEqual(parseEnv(text), { GITHUB_CLIENT_ID: "abc", GITHUB_CLIENT_SECRET: "s e", GITHUB_API_BASE: "http://x" });
});
test("process env wins", () => {
  assert.deepEqual(fromEnvFile(text, { GITHUB_CLIENT_ID: "mine" }), { GITHUB_CLIENT_SECRET: "s e", GITHUB_API_BASE: "http://x" });
});
