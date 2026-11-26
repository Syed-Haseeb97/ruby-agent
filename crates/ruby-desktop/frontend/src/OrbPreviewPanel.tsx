import React, { useState } from "react";
import { Emotion, OperationalState, OrbVisualState } from "./types";
import { LiquidOrbCanvas, usesBlackCore } from "./LiquidOrbCanvas";

const OPERATIONAL_STATES: OperationalState[] = [
  "Idle",
  "Listening",
  "Thinking",
  "Speaking",
  "Acting",
  "Error",
];

const EMOTIONS: Emotion[] = [
  "Neutral",
  "Happy",
  "Excited",
  "Sad",
  "Empathetic",
  "Curious",
  "Surprised",
];

export const OrbPreviewPanel: React.FC = () => {
  const [operational, setOperational] = useState<OperationalState>("Idle");
  const [emotion, setEmotion] = useState<Emotion>("Neutral");
  const [thinkingSpin, setThinkingSpin] = useState<boolean>(true);
  const [speakingActive, setSpeakingActive] = useState<boolean>(false);

  const visualState: OrbVisualState = {
    operational,
    emotion,
    thinking_spin_active: thinkingSpin,
    speaking_active: speakingActive,
  };

  const hasBlackCore = usesBlackCore(visualState);

  return (
    <div className="flex flex-col gap-5 p-6 bg-elevated border border-line-strong rounded-2xl card-shadow font-sans text-fg">
      <div className="flex justify-between items-center gap-4">
        <div>
          <h3 className="font-sans text-xl font-semibold m-0 text-fg">
            Orb Mood &amp; State Verification Matrix
          </h3>
          <p className="mt-1 mb-0 text-muted text-sm">
            Acceptance verification against Python PyQt6 LiquidBlob at commit 7bc2c3a.
          </p>
        </div>

        {/* Status Capsule */}
        <div
          className={`inline-flex items-center gap-2 rounded-full border px-3.5 py-1 font-mono text-[11px] uppercase tracking-wider ${
            hasBlackCore
              ? "border-add/40 bg-add/15 text-add"
              : "border-warn/40 bg-warn/15 text-warn"
          }`}
        >
          <span>Black Core: {hasBlackCore ? "ENABLED" : "NONE (TRANSLUCENT)"}</span>
        </div>
      </div>

      <div className="flex gap-8 items-center">
        {/* Canvas Render Preview */}
        <div className="w-[300px] h-[280px] border border-dashed border-line-strong rounded-2xl bg-bg flex items-center justify-center shrink-0">
          <LiquidOrbCanvas state={visualState} width={300} height={280} />
        </div>

        {/* Controls */}
        <div className="flex-1 flex flex-col gap-4">
          <div>
            <div className="text-muted text-[10.5px] uppercase tracking-wider font-medium mb-2 font-mono">
              Operational States
            </div>
            <div className="flex flex-wrap gap-2">
              {OPERATIONAL_STATES.map((op) => (
                <button
                  key={op}
                  onClick={() => setOperational(op)}
                  className={`px-3 py-1.5 rounded-lg text-[13px] font-sans transition-colors ${
                    operational === op
                      ? "bg-accent text-bg font-medium"
                      : "border border-line bg-elevated text-fg hover:border-line-strong"
                  }`}
                >
                  {op}
                </button>
              ))}
            </div>
          </div>

          <div>
            <div className="text-muted text-[10.5px] uppercase tracking-wider font-medium mb-2 font-mono">
              Emotion Overrides (7 Emotional Expressions)
            </div>
            <div className="flex flex-wrap gap-2">
              {EMOTIONS.map((em) => (
                <button
                  key={em}
                  onClick={() => setEmotion(em)}
                  className={`px-3 py-1.5 rounded-lg text-[13px] font-sans transition-colors ${
                    emotion === em
                      ? "bg-accent text-bg font-medium"
                      : "border border-line bg-elevated text-fg hover:border-line-strong"
                  }`}
                >
                  {em}
                </button>
              ))}
            </div>
          </div>

          <div className="flex gap-6 mt-2">
            <label className="flex items-center gap-2 text-sm text-fg cursor-pointer">
              <input
                type="checkbox"
                checked={thinkingSpin}
                onChange={(e) => setThinkingSpin(e.target.checked)}
                className="accent-accent"
              />
              Thinking 3D Yaw Rotation
            </label>
            <label className="flex items-center gap-2 text-sm text-fg cursor-pointer">
              <input
                type="checkbox"
                checked={speakingActive}
                onChange={(e) => setSpeakingActive(e.target.checked)}
                className="accent-accent"
              />
              Speaking Mouth Animation
            </label>
          </div>
        </div>
      </div>
    </div>
  );
};
