import type { EnvironmentProviders } from "@angular/core";
import { provideIcons } from "@kouji-ui/core";

/**
 * The Cloud glyphs, registered with kouji's icon registry and drawn by
 * `[kjIcon]` (mask + currentColor). The paths are design/CloudApp-00's own
 * 24-unit strokes at 1.7, so the glyphs match the design, not a stock set.
 */
export const CLOUD_ICON_PATHS: Record<string, string> = {
  search: "M11 4a7 7 0 100 14 7 7 0 000-14zM20 20l-4-4",
  plus: "M12 5v14M5 12h14",
  bell: "M6 16V11a6 6 0 1112 0v5l2 2H4l2-2zM10 21h4",
  gear: "M12 9a3 3 0 100 6 3 3 0 000-6zM12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1",
  monitor: "M3 5h18v11H3zM8 20h8M12 16v4",
  list: "M4 6h16M4 12h16M4 18h10",
  layers: "M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5",
  repo: "M6 3h11a1 1 0 011 1v16l-3-2-3 2-3-2-3 2V4a1 1 0 011-1zM9 7h6",
  link: "M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1",
  cloud: "M7 18h10a4 4 0 00.5-7.97A6 6 0 006.1 9.5 4.25 4.25 0 007 18z",
  x: "M6 6l12 12M18 6L6 18",
  "chevron-right": "M9 6l6 6-6 6",
  "chevron-left": "M15 5l-7 7 7 7",
  commit: "M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z",
  relay: "M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z",
  shield: "M12 3l7 4v5c0 4.4-3 7.6-7 9-4-1.4-7-4.6-7-9V7l7-4z",
  key: "M14 10a4 4 0 10-3.9 4H11v2h2v2h3v-3.2A4 4 0 0014 10zM8.5 10.5h.01",
  stop: "M7 7h10v10H7z",
  check: "M5 12l5 5L20 7",
  "arrow-right": "M5 12h14M13 6l6 6-6 6",
  play: "M7 5l11 7-11 7V5z",
  user: "M12 12a4 4 0 100-8 4 4 0 000 8zM4 21a8 8 0 0116 0",
  terminal: "M4 5h16v14H4zM7 9l3 3-3 3M12 15h5",
  phone: "M8 2h8a2 2 0 012 2v16a2 2 0 01-2 2H8a2 2 0 01-2-2V4a2 2 0 012-2zM11 18h2",
  mail: "M4 6h16v12H4zM4 7l8 6 8-6",
  github:
    "M9 19c-4 1.5-4-2-6-2.5M15 21v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 00-1.3-3.2 4.2 4.2 0 00-.1-3.2s-1-.3-3.4 1.3a11.6 11.6 0 00-6 0C6.8 2.8 5.8 3.1 5.8 3.1a4.2 4.2 0 00-.1 3.2A4.6 4.6 0 004.4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21",
  menu: "M4 6h16M4 12h16M4 18h16",
  // The names kouji's own components ask for (select caret, toasts, alerts).
  "chevron-down": "M6 9l6 6 6-6",
  "chevron-up": "M6 15l6-6 6 6",
  circle: "M12 4a8 8 0 100 16 8 8 0 000-16z",
  info: "M12 4a8 8 0 100 16 8 8 0 000-16zM12 11v5M12 8h.01",
  "x-circle": "M12 4a8 8 0 100 16 8 8 0 000-16zM9 9l6 6M15 9l-6 6",
  "alert-triangle": "M12 4l9 16H3l9-16zM12 10v4M12 17h.01",
  eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 100 6 3 3 0 000-6z",
  "eye-off": "M3 3l18 18M10.6 6.1A9.9 9.9 0 0112 6c6 0 10 6 10 6a17 17 0 01-3.2 3.8M6.1 6.9C3.6 8.5 2 12 2 12s4 7 10 7c1.6 0 3-.4 4.3-1",
};

function svg(d: string): string {
  const body = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='black' stroke-width='1.7' stroke-linecap='round' stroke-linejoin='round'><path d='${d}'/></svg>`;
  return `url("data:image/svg+xml;utf8,${encodeURIComponent(body)}")`;
}

export function provideCloudIcons(): EnvironmentProviders {
  const map: Record<string, string> = {};
  for (const [name, d] of Object.entries(CLOUD_ICON_PATHS)) map[name] = svg(d);
  return provideIcons(map);
}
