export const GITHUB_KEYS: string[];
export function parseEnv(text: string, keys?: string[]): Record<string, string>;
export function fromEnvFile(text: string, env?: Record<string, string | undefined>, keys?: string[]): Record<string, string>;
