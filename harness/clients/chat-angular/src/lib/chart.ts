/**
 * A `chart` surface (decision 0090) as the ECharts option `kj-chart` draws.
 * Readable without colour: every value is labelled, and the series carry
 * decal patterns, so two series never differ by colour alone.
 */

import type { SurfaceKind } from "@getorrery/protocol";
import type { EChartsOption } from "echarts";

export type ChartSurface = Extract<SurfaceKind, { t: "chart" }>;

/** The colours a theme gives, read from the host's tokens; empty uses ECharts' own. */
export interface ChartInk {
  palette: string[];
  /** Axis and label text. */
  text?: string;
}

/** The height a chart takes: one row for a sparkline. */
export function chartHeight(kind: ChartSurface["kind"], row: boolean): number {
  if (kind === "sparkline" || row) return 28;
  return kind === "gauge" || kind === "donut" ? 180 : 200;
}

export function chartOption(c: ChartSurface, ink: ChartInk = { palette: [] }): EChartsOption {
  const unit = c.unit ?? "";
  const labels = c.labels ?? [];
  const series = c.series ?? [];
  const fmt = (v: unknown): string => `${v}${unit}`;
  const base: EChartsOption = {
    animation: false,
    aria: { enabled: true, decal: { show: true } },
    ...(ink.palette.length > 0 ? { color: ink.palette } : {}),
    textStyle: ink.text ? { color: ink.text } : {},
    tooltip: { trigger: c.kind === "donut" || c.kind === "scatter" ? "item" : "axis", valueFormatter: (v) => fmt(v) },
  };
  const label = { show: true, formatter: (p: { value: unknown }) => fmt(Array.isArray(p.value) ? p.value[1] : p.value) };
  const legend = series.length > 1 ? { legend: { top: 0, textStyle: ink.text ? { color: ink.text } : {} } } : {};
  const grid = { grid: { left: 8, right: 36, top: series.length > 1 ? 28 : 8, bottom: 8, containLabel: true } };
  switch (c.kind) {
    case "sparkline":
      return {
        ...base,
        aria: { enabled: true },
        grid: { left: 0, right: 0, top: 2, bottom: 2 },
        xAxis: { type: "category", show: false, data: labels },
        yAxis: { type: "value", show: false, scale: true },
        series: [{ type: "line", showSymbol: false, data: series[0]?.values ?? [], lineStyle: { width: 1.5 } }],
      };
    case "bars":
      return {
        ...base, ...legend, ...grid,
        xAxis: { type: "value", axisLabel: { formatter: fmt } },
        yAxis: { type: "category", data: labels, inverse: true },
        series: series.map((s) => ({ type: "bar", name: s.label, data: s.values ?? [], label: { ...label, position: "right" } })),
      };
    case "columns":
    case "stacked":
      return {
        ...base, ...legend, ...grid,
        xAxis: { type: "category", data: labels },
        yAxis: { type: "value", axisLabel: { formatter: fmt } },
        series: series.map((s) => ({
          type: "bar",
          name: s.label,
          data: s.values ?? [],
          ...(c.kind === "stacked" ? { stack: "all", label: { ...label, position: "inside" } } : { label: { ...label, position: "top" } }),
        })),
      };
    case "line":
    case "area":
      return {
        ...base, ...legend, ...grid,
        xAxis: { type: "category", data: labels, boundaryGap: false },
        yAxis: { type: "value", axisLabel: { formatter: fmt } },
        // Each series its own marker shape: lines differ without colour.
        series: series.map((s, i) => ({
          type: "line",
          name: s.label,
          data: s.values ?? [],
          symbol: SYMBOLS[i % SYMBOLS.length],
          symbolSize: 6,
          label: { ...label, position: "top" },
          ...(c.kind === "area" ? { areaStyle: { opacity: 0.25 } } : {}),
        })),
      };
    case "scatter":
      return {
        ...base, ...legend, ...grid,
        xAxis: { type: "value", scale: true },
        yAxis: { type: "value", scale: true, axisLabel: { formatter: fmt } },
        series: series.map((s, i) => ({ type: "scatter", name: s.label, data: pairs(s.values ?? []), symbol: SYMBOLS[i % SYMBOLS.length] })),
      };
    case "donut": {
      const values = series[0]?.values ?? [];
      return {
        ...base,
        legend: { orient: "vertical", left: 0, top: "middle", textStyle: ink.text ? { color: ink.text } : {} },
        series: [{
          type: "pie",
          name: series[0]?.label ?? "",
          radius: ["48%", "72%"],
          center: ["65%", "50%"],
          data: values.map((v, i) => ({ name: labels[i] ?? String(i + 1), value: v })),
          label: { show: true, formatter: (p: { name: string; value: unknown; percent?: number }) => `${p.name} ${fmt(p.value)}` },
        }],
      };
    }
    case "gauge": {
      const [value, max] = gauge(c);
      return {
        ...base,
        series: [{
          type: "gauge",
          name: series[0]?.label ?? "",
          min: 0,
          max,
          progress: { show: true },
          detail: { formatter: () => `${fmt(value)} of ${fmt(max)}`, fontSize: 14, color: ink.text },
          data: [{ value, name: series[0]?.label ?? "" }],
        }],
      };
    }
    default:
      return base;
  }
}

/** Marker shapes per series, in order. */
const SYMBOLS = ["circle", "rect", "triangle", "diamond", "pin", "arrow"];

/** `scatter`'s values, read as x, y pairs. An odd last value is dropped. */
export function pairs(values: number[]): [number, number][] {
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < values.length; i += 2) out.push([values[i]!, values[i + 1]!]);
  return out;
}

/** A gauge's value and maximum: `series[0].values = [value, max]`, max 100 when absent (the rule every client draws). */
export function gauge(c: ChartSurface): [number, number] {
  const first = c.series[0]?.values ?? [];
  const value = first[0] ?? 0;
  const max = first[1] ?? 100;
  return [value, max];
}
