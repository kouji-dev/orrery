import { ChangeDetectionStrategy, Component, input } from "@angular/core";

/** The Orrery mark, static, as the brand cell draws it (design/CloudApp-00). */
@Component({
  selector: "cw-mark",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "mark" },
  template: `
    <svg [attr.width]="size()" [attr.height]="size()" viewBox="0 0 100 100" role="img" aria-label="Orrery mark">
      <defs>
        <linearGradient [attr.id]="uid + 'r'" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="#ff5d9e"></stop><stop offset=".5" stop-color="#a855f7"></stop><stop offset="1" stop-color="#22d3ee"></stop>
        </linearGradient>
        <radialGradient [attr.id]="uid + 'c'">
          <stop offset="0" stop-color="#ffffff"></stop><stop offset=".45" stop-color="#a855f7"></stop><stop offset="1" stop-color="#a855f7" stop-opacity="0"></stop>
        </radialGradient>
      </defs>
      @if (!draw()) { <rect width="100" height="100" rx="22" fill="#090a0f"></rect> }
      <path [attr.d]="d" fill="none" [attr.stroke]="'url(#' + uid + 'r)'" [attr.stroke-width]="draw() ? 4 : 5" stroke-linejoin="round" [attr.pathLength]="draw() ? 1000 : null" [class.draw]="draw()"></path>
      <circle cx="50" cy="50" r="13" [attr.fill]="'url(#' + uid + 'c)'" [class.core-pulse]="draw()"></circle>
    </svg>
  `,
})
export class MarkComponent {
  readonly size = input(24);
  /** The boot screen: the orbit draws itself, no plate (design/PhoneApp-01). */
  readonly draw = input(false);
  protected readonly d = MARK_PATH;
  protected readonly uid = `cw-mark-${(markSeq += 1)}`;
}

let markSeq = 0;
const MARK_PATH = "M85.0 50.0 L84.8 48.7 L84.1 47.4 L83.0 46.3 L81.4 45.4 L79.6 44.7 L77.4 44.4 L74.9 44.4 L72.3 44.8 L69.6 45.7 L66.9 46.9 L64.3 48.5 L61.7 50.4 L59.4 52.7 L57.3 55.3 L55.5 58.1 L54.0 61.0 L53.0 64.0 L52.3 67.1 L51.9 70.0 L52.0 72.8 L52.4 75.4 L53.1 77.8 L54.1 79.7 L55.3 81.3 L56.7 82.5 L58.1 83.2 L59.5 83.5 L60.8 83.3 L62.0 82.7 L63.0 81.6 L63.7 80.2 L64.1 78.5 L64.1 76.5 L63.8 74.3 L63.0 72.0 L61.8 69.7 L60.2 67.3 L58.2 65.1 L55.9 63.1 L53.2 61.3 L50.3 59.8 L47.2 58.6 L44.0 57.7 L40.8 57.2 L37.6 57.1 L34.5 57.4 L31.6 58.0 L28.9 59.0 L26.6 60.2 L24.6 61.6 L23.0 63.1 L21.8 64.7 L21.2 66.4 L20.9 67.9 L21.1 69.4 L21.7 70.6 L22.7 71.5 L24.0 72.1 L25.5 72.4 L27.3 72.2 L29.2 71.6 L31.1 70.6 L33.1 69.2 L35.0 67.3 L36.7 65.1 L38.1 62.5 L39.4 59.6 L40.3 56.5 L40.8 53.3 L41.0 50.0 L40.8 46.7 L40.3 43.5 L39.4 40.4 L38.1 37.5 L36.7 34.9 L35.0 32.7 L33.1 30.8 L31.1 29.4 L29.2 28.4 L27.3 27.8 L25.5 27.6 L24.0 27.9 L22.7 28.5 L21.7 29.4 L21.1 30.6 L20.9 32.1 L21.2 33.6 L21.8 35.3 L23.0 36.9 L24.6 38.4 L26.6 39.8 L28.9 41.0 L31.6 42.0 L34.5 42.6 L37.6 42.9 L40.8 42.8 L44.0 42.3 L47.2 41.4 L50.3 40.2 L53.2 38.7 L55.9 36.9 L58.2 34.9 L60.2 32.7 L61.8 30.3 L63.0 28.0 L63.8 25.7 L64.1 23.5 L64.1 21.5 L63.7 19.8 L63.0 18.4 L62.0 17.3 L60.8 16.7 L59.5 16.5 L58.1 16.8 L56.7 17.5 L55.3 18.7 L54.1 20.3 L53.1 22.2 L52.4 24.6 L52.0 27.2 L51.9 30.0 L52.3 32.9 L53.0 36.0 L54.0 39.0 L55.5 41.9 L57.3 44.7 L59.4 47.3 L61.7 49.6 L64.3 51.5 L66.9 53.1 L69.6 54.3 L72.3 55.2 L74.9 55.6 L77.4 55.6 L79.6 55.3 L81.4 54.6 L83.0 53.7 L84.1 52.6 L84.8 51.3 L85.0 50.0 Z";
