import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LiquidOrbCanvas } from "./LiquidOrbCanvas";
import { OrbVisualState, SequencedOrbEvent } from "./types";

export const OrbView: React.FC = () => {
  const [orbState, setOrbState] = useState<OrbVisualState>({
    operational: "Idle",
    emotion: "Neutral",
    thinking_spin_active: false,
    speaking_active: false,
  });

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    invoke<SequencedOrbEvent>("get_orb_state")
      .then((res) => {
        if (res && res.state) {
          setOrbState(res.state);
        }
      })
      .catch(() => {});

    listen<SequencedOrbEvent>("orb_state_changed", (ev) => {
      setOrbState(ev.payload.state);
    })
      .then((u) => {
        unlisten = u;
      })
      .catch(() => {});

    return () => {
      unlisten?.();
    };
  }, []);

  const isLiveActing = orbState.operational === "Acting";

  return (
    <div
      style={{
        width: 300,
        height: 280,
        background: "transparent",
        overflow: "hidden",
        position: "relative",
      }}
    >
      <LiquidOrbCanvas state={orbState} width={300} height={280} />
      {isLiveActing && (
        <div
          data-testid="live-indicator"
          style={{
            position: "absolute",
            top: 12,
            right: 14,
            display: "inline-flex",
            alignItems: "center",
            gap: "6px",
            borderRadius: "9999px",
            border: "1px solid #C8C2B5",
            backgroundColor: "#F8E9E4",
            padding: "2px 10px",
            fontFamily: "Geist Mono, monospace",
            fontSize: "11px",
            fontWeight: 600,
            textTransform: "uppercase",
            letterSpacing: "0.1em",
            color: "#B53A26",
            userSelect: "none",
            pointerEvents: "none",
          }}
        >
          <span
            style={{
              width: "6px",
              height: "6px",
              borderRadius: "9999px",
              backgroundColor: "#B53A26",
              display: "inline-block",
            }}
          />
          LIVE
        </div>
      )}
    </div>
  );
};
