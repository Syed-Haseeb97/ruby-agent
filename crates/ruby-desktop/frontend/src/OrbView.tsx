import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LiquidOrbCanvas } from "./LiquidOrbCanvas";
import { OrbVisualState, SequencedOrbEvent } from "./types";

const SIZE_MAP: Record<string, number> = {
  Small: 56,
  Medium: 72,
  Large: 104,
};

export const OrbView: React.FC = () => {
  const [orbState, setOrbState] = useState<OrbVisualState>({
    operational: "Idle",
    emotion: "Neutral",
    thinking_spin_active: false,
    speaking_active: false,
  });
  const [orbSize, setOrbSize] = useState<number>(72);
  const [dictationError, setDictationError] = useState<string | null>(null);
  const [ttsRms, setTtsRms] = useState<number>(0);

  const dragRef = useRef<{
    active: boolean;
    moved: boolean;
    startScreenX: number;
    startScreenY: number;
    startWinX: number;
    startWinY: number;
  }>({
    active: false,
    moved: false,
    startScreenX: 0,
    startScreenY: 0,
    startWinX: 0,
    startWinY: 0,
  });

  const clickThroughRef = useRef<boolean>(false);

  useEffect(() => {
    let unlistenState: (() => void) | undefined;
    let unlistenSize: (() => void) | undefined;
    let unlistenErr: (() => void) | undefined;
    let unlistenRms: (() => void) | undefined;

    invoke<SequencedOrbEvent>("get_orb_state")
      .then((res) => {
        if (res && res.state) {
          setOrbState(res.state);
        }
      })
      .catch(() => {});

    invoke<{ orb_size?: string }>("get_app_config")
      .then((cfg) => {
        if (cfg?.orb_size && SIZE_MAP[cfg.orb_size]) {
          setOrbSize(SIZE_MAP[cfg.orb_size]);
        }
      })
      .catch(() => {});

    listen<SequencedOrbEvent>("orb_state_changed", (ev) => {
      setOrbState(ev.payload.state);
    })
      .then((u) => {
        unlistenState = u;
      })
      .catch(() => {});

    listen<{ size: number }>("orb_size_changed", (ev) => {
      if (ev.payload?.size) {
        setOrbSize(ev.payload.size);
      }
    })
      .then((u) => {
        unlistenSize = u;
      })
      .catch(() => {});

    listen<{ message: string }>("dictation_error", (ev) => {
      if (ev.payload?.message) {
        setDictationError(ev.payload.message);
        setTimeout(() => setDictationError(null), 5000);
      }
    })
      .then((u) => {
        unlistenErr = u;
      })
      .catch(() => {});

    listen<{ rms: number }>("orb_tts_rms", (ev) => {
      if (typeof ev.payload?.rms === "number") {
        setTtsRms(ev.payload.rms);
      }
    })
      .then((u) => {
        unlistenRms = u;
      })
      .catch(() => {});

    return () => {
      unlistenState?.();
      unlistenSize?.();
      unlistenErr?.();
      unlistenRms?.();
    };
  }, []);

  const isInsideOrbCircle = (clientX: number, clientY: number): boolean => {
    const cx = orbSize / 2;
    const cy = orbSize / 2;
    const r = orbSize * 0.42;
    const dx = clientX - cx;
    const dy = clientY - cy;
    return dx * dx + dy * dy <= r * r;
  };

  const handlePointerDown = async (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    if (!isInsideOrbCircle(e.clientX, e.clientY)) return;

    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    let winX = 0;
    let winY = 0;
    try {
      const pos = await getCurrentWindow().outerPosition();
      winX = pos.x;
      winY = pos.y;
    } catch {
      // Fallback when running outside Tauri webview (e.g. vitest)
    }

    dragRef.current = {
      active: true,
      moved: false,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      startWinX: winX,
      startWinY: winY,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragRef.current.active) {
      const dpr = window.devicePixelRatio || 1;
      const dxScreen = e.screenX - dragRef.current.startScreenX;
      const dyScreen = e.screenY - dragRef.current.startScreenY;
      if (!dragRef.current.moved && Math.hypot(dxScreen, dyScreen) >= 4) {
        dragRef.current.moved = true;
      }
      if (dragRef.current.moved) {
        const nextX = Math.round(dragRef.current.startWinX + dxScreen * dpr);
        const nextY = Math.round(dragRef.current.startWinY + dyScreen * dpr);
        invoke("move_orb_window", { x: nextX, y: nextY }).catch(() => {});
      }
      return;
    }

    // Circle hit-test: clicks outside the orb circle pass through
    const inside = isInsideOrbCircle(e.clientX, e.clientY);
    const shouldPassThrough = !inside;
    if (shouldPassThrough !== clickThroughRef.current) {
      clickThroughRef.current = shouldPassThrough;
      invoke("toggle_orb_click_through", { enable: shouldPassThrough }).catch(() => {});
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    const wasMoved = dragRef.current.moved;
    dragRef.current.active = false;
    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore
    }

    if (!wasMoved) {
      invoke("toggle_console_window").catch(() => {});
    } else {
      const dpr = window.devicePixelRatio || 1;
      invoke("finish_orb_drag", {
        dragX: Math.round(e.screenX * dpr),
        dragY: Math.round(e.screenY * dpr),
      }).catch(() => {});
    }
  };

  return (
    <div
      data-testid="orb-root"
      title={dictationError || "Ruby Orb — click to toggle console, drag to move"}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      style={{
        width: orbSize,
        height: orbSize,
        background: "transparent",
        backgroundColor: "transparent",
        overflow: "hidden",
        position: "relative",
        cursor: "grab",
        userSelect: "none",
        border: "none",
        outline: "none",
        boxShadow: "none",
      }}
    >
      <LiquidOrbCanvas state={orbState} width={orbSize} height={orbSize} ttsRms={ttsRms} />
      {dictationError && (
        <div
          data-testid="orb-dictation-error"
          style={{
            position: "absolute",
            bottom: 2,
            left: "50%",
            transform: "translateX(-50%)",
            borderRadius: "9999px",
            backgroundColor: "var(--accent-risk)",
            color: "var(--text-on-accent)",
            fontFamily: "var(--font-mono)",
            fontSize: "9px",
            fontWeight: 600,
            padding: "1px 5px",
            whiteSpace: "nowrap",
            pointerEvents: "none",
          }}
        >
          ERR
        </div>
      )}
    </div>
  );
};
