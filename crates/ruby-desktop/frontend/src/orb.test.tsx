import { describe, it, expect, vi } from "vitest";
import {
  computeMouthOpenness,
  computeOrbFrameIntervalMs,
  computeSyntheticSyllableEnvelope,
  renderLiquidOrbFrame,
} from "./LiquidOrbCanvas";
import { Emotion, OrbVisualState } from "./types";

function createMockCanvasContext() {
  const calls: { method: string; args: unknown[] }[] = [];
  const fakeGrad = { addColorStop: vi.fn() };
  const ctx = {
    clearRect: vi.fn((...args: unknown[]) => calls.push({ method: "clearRect", args })),
    save: vi.fn(),
    restore: vi.fn(),
    translate: vi.fn(),
    beginPath: vi.fn(() => calls.push({ method: "beginPath", args: [] })),
    closePath: vi.fn(),
    moveTo: vi.fn((...args: unknown[]) => calls.push({ method: "moveTo", args })),
    lineTo: vi.fn((...args: unknown[]) => calls.push({ method: "lineTo", args })),
    quadraticCurveTo: vi.fn((...args: unknown[]) =>
      calls.push({ method: "quadraticCurveTo", args })
    ),
    arc: vi.fn((...args: unknown[]) => calls.push({ method: "arc", args })),
    ellipse: vi.fn((...args: unknown[]) => calls.push({ method: "ellipse", args })),
    fill: vi.fn(() => calls.push({ method: "fill", args: [] })),
    stroke: vi.fn(() => calls.push({ method: "stroke", args: [] })),
    createRadialGradient: vi.fn(() => fakeGrad),
    createLinearGradient: vi.fn(() => fakeGrad),
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    lineCap: "butt",
  } as unknown as CanvasRenderingContext2D;

  return { ctx, calls };
}

const ALL_EMOTIONS: Emotion[] = [
  "Neutral",
  "Happy",
  "Excited",
  "Sad",
  "Empathetic",
  "Curious",
  "Surprised",
];

describe("LiquidOrbCanvas Speaking Mouth & Frame Rate", () => {
  it("renders a mouth during Speaking for all 7 emotions", () => {
    for (const emotion of ALL_EMOTIONS) {
      const { ctx, calls } = createMockCanvasContext();
      const state: OrbVisualState = {
        operational: "Speaking",
        emotion,
        thinking_spin_active: false,
        speaking_active: true,
      };
      renderLiquidOrbFrame(ctx, state, 300, 280, 0.5, 0, false, 0.6);

      // Eyes draw 2 ellipses or 2 quadraticCurveTo arcs; mouth adds extra ellipse or quadraticCurveTo calls
      const mouthPrimitives = calls.filter(
        (c) => c.method === "ellipse" || c.method === "quadraticCurveTo"
      );
      expect(mouthPrimitives.length).toBeGreaterThanOrEqual(3);
    }
  });

  it("scales mouth openness with given ttsRms amplitude", () => {
    const low = computeMouthOpenness(0.5, 0.1, "Hello world");
    const high = computeMouthOpenness(0.5, 0.9, "Hello world");
    expect(low).toBeCloseTo(0.1, 3);
    expect(high).toBeCloseTo(0.9, 3);
    expect(high).toBeGreaterThan(low);

    // Verify rendered mouth geometry changes between low and high openness
    const lowMock = createMockCanvasContext();
    const highMock = createMockCanvasContext();
    const state: OrbVisualState = {
      operational: "Speaking",
      emotion: "Neutral",
      thinking_spin_active: false,
      speaking_active: true,
    };

    renderLiquidOrbFrame(lowMock.ctx, state, 300, 280, 0.5, 0, false, low);
    renderLiquidOrbFrame(highMock.ctx, state, 300, 280, 0.5, 0, false, high);

    const lowEllipses = lowMock.calls.filter((c) => c.method === "ellipse");
    const highEllipses = highMock.calls.filter((c) => c.method === "ellipse");
    const lastLow = lowEllipses[lowEllipses.length - 1].args as number[];
    const lastHigh = highEllipses[highEllipses.length - 1].args as number[];
    // ry (index 3) should be larger for higher amplitude
    expect(lastHigh[3]).toBeGreaterThan(lastLow[3]);
  });

  it("falls back to synthetic syllable envelope that pauses on punctuation", () => {
    const text = "Hi. Ok";
    // At t = 2 / 14 (~0.143s), idx = 2 -> '.' punctuation pause
    const paused = computeSyntheticSyllableEnvelope(text, 2.1 / 14.0);
    const active = computeSyntheticSyllableEnvelope(text, 0.5 / 14.0);
    expect(paused).toBeLessThan(0.1);
    expect(active).toBeGreaterThan(paused);
  });

  it("caps frame rate to ~30fps ONLY while Thinking or Speaking, and <=12fps when Idle", () => {
    expect(computeOrbFrameIntervalMs("Thinking")).toBeCloseTo(1000 / 30, 1);
    expect(computeOrbFrameIntervalMs("Speaking")).toBeCloseTo(1000 / 30, 1);
    expect(computeOrbFrameIntervalMs("Idle")).toBeGreaterThanOrEqual(1000 / 12 - 0.01);
    expect(computeOrbFrameIntervalMs("Listening")).toBeGreaterThanOrEqual(1000 / 12 - 0.01);
  });
});
