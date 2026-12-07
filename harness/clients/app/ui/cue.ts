// Orrery's own notification cues (`[notifications] cue`): the old ADE's five, made here as WAV bytes (no audio files)
// and played by nsh's `Sound` at `[notifications] volume`. A cue that does not play (no device, a refusal) is silence;
// the host is told once (`orrery.cueFailed`) and writes one line in the log.
import * as nsh from "nsh";
import { post } from "./orrery.js";

export const CUES = ["ping", "chime", "pop", "glass", "submarine"] as const;
export type Cue = (typeof CUES)[number];

type Tone = { wave: "sine" | "triangle"; freq: number; glide?: number; at: number; dur: number; peak: number };
/** As the old ADE's (`notification-sound.ts`): start pitch, glide target, delay and length in seconds, peak. */
const TONES: Record<Cue, Tone[]> = {
  ping: [{ wave: "sine", freq: 880, at: 0, dur: 0.25, peak: 1 }],
  chime: [
    { wave: "sine", freq: 659.25, at: 0, dur: 0.5, peak: 0.9 },
    { wave: "sine", freq: 830.61, at: 0.12, dur: 0.6, peak: 0.7 },
  ],
  pop: [{ wave: "triangle", freq: 420, glide: 130, at: 0, dur: 0.12, peak: 1 }],
  glass: [
    { wave: "sine", freq: 1567.98, at: 0, dur: 0.35, peak: 0.8 },
    { wave: "sine", freq: 2349.32, at: 0.03, dur: 0.3, peak: 0.5 },
  ],
  submarine: [{ wave: "sine", freq: 220, glide: 110, at: 0, dur: 0.7, peak: 1 }],
};
const RATE = 22050;

/** `cue` as a 16-bit mono WAV file: a 5 ms attack, then an exponential fall, as the old WebAudio envelope. */
export function wav(cue: Cue): Uint8Array {
  const tones = TONES[cue];
  const len = Math.ceil(RATE * Math.max(...tones.map((t) => t.at + t.dur)));
  const pcm = new Float32Array(len);
  const attack = RATE * 0.005;
  for (const t of tones) {
    const start = Math.round(t.at * RATE);
    const n = Math.round(t.dur * RATE);
    let phase = 0;
    for (let i = 0; i < n && start + i < len; i++) {
      const f = t.glide ? t.freq * Math.pow(t.glide / t.freq, i / n) : t.freq;
      phase = (phase + f / RATE) % 1;
      const w = t.wave === "sine" ? Math.sin(2 * Math.PI * phase) : 1 - 4 * Math.abs(phase - 0.5);
      const env = i < attack ? i / attack : Math.pow(0.0001, (i - attack) / (n - attack));
      pcm[start + i] += w * env * t.peak;
    }
  }
  const out = new Uint8Array(44 + len * 2);
  const d = new DataView(out.buffer);
  const ascii = (at: number, s: string) => [...s].forEach((c, i) => d.setUint8(at + i, c.charCodeAt(0)));
  ascii(0, "RIFF");
  d.setUint32(4, 36 + len * 2, true);
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  d.setUint32(16, 16, true);
  d.setUint16(20, 1, true);
  d.setUint16(22, 1, true);
  d.setUint32(24, RATE, true);
  d.setUint32(28, RATE * 2, true);
  d.setUint16(32, 2, true);
  d.setUint16(34, 16, true);
  ascii(36, "data");
  d.setUint32(40, len * 2, true);
  // 0.6: two tones at their peaks together stay under full scale.
  for (let i = 0; i < len; i++) d.setInt16(44 + i * 2, Math.round(Math.max(-1, Math.min(1, pcm[i] * 0.6)) * 32767), true);
  return out;
}

const loaded = new Map<Cue, Promise<any>>();
let told = false;
const failed = (e: any) => {
  if (!told) post("cueFailed", { why: String(e?.code ?? e?.message ?? e) });
  told = true;
};

/** The cue's sound, loaded once; again when what loaded it has gone (a freed sound lasts 0 s). */
function sound(cue: Cue): Promise<any> {
  const load = () => {
    const p = (nsh as any).Sound.load(wav(cue));
    loaded.set(cue, p);
    return p;
  };
  const had = loaded.get(cue);
  return had ? had.then((s: any) => (s.duration > 0 ? s : load()), load) : load();
}

/** Plays `cue` at `volume` (0 to 100, squared into the gain as the old ADE did); nothing for 0, `system` or `none`. */
export function playCue(cue: string, volume: number): void {
  const v = Math.min(100, Math.max(0, Number(volume) || 0)) / 100;
  if (!(CUES as readonly string[]).includes(cue) || v <= 0) return;
  if (!(nsh as any).Sound) return failed("no sound in this window");
  sound(cue as Cue).then((s: any) => s.play({ volume: v * v })).catch(failed);
}
