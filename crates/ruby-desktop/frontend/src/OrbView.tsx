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
    nativeDragStarted: boolean;
    startScreenX: number;
    startScreenY: number;
    lastScreenX: number;
    lastScreenY: number;
  }>({
    active: false,
    moved: false,
    nativeDragStarted: false,
    startScreenX: 0,
    startScreenY: 0,
    lastScreenX: 0,
    lastScreenY: 0,
  });

  const clickThroughRef = useRef<boolean>(false);
  const movedDebounceRef = useRef<number | null>(null);

  useEffect(() => {
    let unlistenState: (() => void) | undefined;
    let unlistenSize: (() => void) | undefined;
    let unlistenErr: (() => void) | undefined;
    let unlistenRms: (() => void) | undefined;
    let unlistenMoved: (() => void) | undefined;

    invoke<SequencedOrbEvent>("get_orb_state")
      .then((res) => {
        if (res && res.state) {
          setOrbState(res.state);
        }
      })
      .catch((err) => console.debug("[orb] get_orb_state error:", err));

    invoke<{ orb_size?: string }>("get_app_config")
      .then((cfg) => {
        if (cfg?.orb_size && SIZE_MAP[cfg.orb_size]) {
          setOrbSize(SIZE_MAP[cfg.orb_size]);
        }
      })
      .catch((err) => console.debug("[orb] get_app_config error:", err));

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

    // Persist/snap position after native startDragging() moves settle (pointerup often does not fire after WM_NCLBUTTONDOWN)
    try {
      const win = getCurrentWindow();
      if (typeof win?.onMoved === "function") {
        win
          .onMoved(({ payload }) => {
            if (!dragRef.current.nativeDragStarted) return;
            if (movedDebounceRef.current !== null) {
              window.clearTimeout(movedDebounceRef.current);
            }
            movedDebounceRef.current = window.setTimeout(() => {
              dragRef.current.nativeDragStarted = false;
              dragRef.current.active = false;
              const cx = Math.round(payload.x + orbSize / 2);
              const cy = Math.round(payload.y + orbSize / 2);
              console.debug("[orb] onMoved settled -> finish_orb_drag", { x: payload.x, y: payload.y, cx, cy });
              invoke("finish_orb_drag", { dragX: cx, dragY: cy }).catch((err) =>
                console.debug("[orb] finish_orb_drag error:", err)
              );
            }, 180);
          })
          .then((u) => {
            unlistenMoved = u;
          })
          .catch((err) => console.debug("[orb] onMoved subscribe error:", err));
      }
    } catch {
      // Non-Tauri test environment
    }

    return () => {
      if (movedDebounceRef.current !== null) {
        window.clearTimeout(movedDebounceRef.current);
      }
      unlistenState?.();
      unlistenSize?.();
      unlistenErr?.();
      unlistenRms?.();
      unlistenMoved?.();
    };
  }, [orbSize]);

  const isInsideOrbCircle = (clientX: number, clientY: number): boolean => {
    const cx = orbSize / 2;
    const cy = orbSize / 2;
    const r = orbSize * 0.42;
    const dx = clientX - cx;
    const dy = clientY - cy;
    return dx * dx + dy * dy <= r * r;
  };

  const ensureClickThroughDisabled = () => {
    if (clickThroughRef.current) {
      clickThroughRef.current = false;
      console.debug("[orb] clickThrough -> false");
      invoke("toggle_orb_click_through", { enable: false }).catch((err) =>
        console.debug("[orb] toggle_orb_click_through(false) error:", err)
      );
    }
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const inside = isInsideOrbCircle(e.clientX, e.clientY);
    console.debug("[orb] pointerdown", {
      clientX: e.clientX,
      clientY: e.clientY,
      screenX: e.screenX,
      screenY: e.screenY,
      inside,
      clickThrough: clickThroughRef.current,
    });
    if (!inside) return;

    ensureClickThroughDisabled();

    // Mark drag active synchronously before any async outerPosition() logging so fast clicks/drags are never dropped
    dragRef.current = {
      active: true,
      moved: false,
      nativeDragStarted: false,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      lastScreenX: e.screenX,
      lastScreenY: e.screenY,
    };

    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      // Ignore in test environments
    }

    try {
      const win = getCurrentWindow();
      if (typeof win?.outerPosition === "function") {
        win
          .outerPosition()
          .then((pos) => console.debug("[orb] outerPosition", pos))
          .catch((err) => console.debug("[orb] outerPosition unavailable:", err));
      }
    } catch (err) {
      console.debug("[orb] outerPosition threw:", err);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragRef.current.active) {
      ensureClickThroughDisabled();
      const dxScreen = e.screenX - dragRef.current.startScreenX;
      const dyScreen = e.screenY - dragRef.current.startScreenY;
      dragRef.current.lastScreenX = e.screenX;
      dragRef.current.lastScreenY = e.screenY;

      if (!dragRef.current.moved && Math.hypot(dxScreen, dyScreen) >= 4) {
        dragRef.current.moved = true;
        dragRef.current.nativeDragStarted = true;
        console.debug("[orb] pointermove >= 4px -> calling startDragging()", { dxScreen, dyScreen });
        try {
          (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
        } catch {
          // Ignore
        }
        try {
          const win = getCurrentWindow();
          if (typeof win?.startDragging === "function") {
            Promise.resolve(win.startDragging()).catch((err) => {
              console.debug("[orb] startDragging failed, fallback to move_orb_window:", err);
              const dpr = window.devicePixelRatio || 1;
              invoke("move_orb_window", {
                x: Math.round(e.screenX * dpr - (orbSize * dpr) / 2),
                y: Math.round(e.screenY * dpr - (orbSize * dpr) / 2),
              }).catch((mErr) => console.debug("[orb] move_orb_window fallback error:", mErr));
            });
          } else {
            const dpr = window.devicePixelRatio || 1;
            invoke("move_orb_window", {
              x: Math.round(e.screenX * dpr - (orbSize * dpr) / 2),
              y: Math.round(e.screenY * dpr - (orbSize * dpr) / 2),
            }).catch((mErr) => console.debug("[orb] move_orb_window error:", mErr));
          }
        } catch (err) {
          console.debug("[orb] startDragging threw:", err);
        }
      }
      return;
    }

    // Circle hit-test: keep WS_EX_TRANSPARENT OFF while pointer is inside the orb circle
    const inside = isInsideOrbCircle(e.clientX, e.clientY);
    const shouldPassThrough = !inside;
    if (shouldPassThrough !== clickThroughRef.current) {
      clickThroughRef.current = shouldPassThrough;
      console.debug("[orb] hover clickThrough ->", shouldPassThrough);
      invoke("toggle_orb_click_through", { enable: shouldPassThrough }).catch((err) =>
        console.debug("[orb] toggle_orb_click_through error:", err)
      );
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current.active) return;
    const wasMoved = dragRef.current.moved;
    dragRef.current.active = false;
    console.debug("[orb] pointerup", { wasMoved, screenX: e.screenX, screenY: e.screenY });

    try {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore
    }

    if (!wasMoved) {
      invoke("toggle_console_window").catch((err) =>
        console.debug("[orb] toggle_console_window error:", err)
      );
    } else if (!dragRef.current.nativeDragStarted) {
      const dpr = window.devicePixelRatio || 1;
      invoke("finish_orb_drag", {
        dragX: Math.round(e.screenX * dpr),
        dragY: Math.round(e.screenY * dpr),
      }).catch((err) => console.debug("[orb] finish_orb_drag error:", err));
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
