import React from "react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";

const mockInvoke = vi.fn().mockResolvedValue(null);
const mockStartDragging = vi.fn().mockResolvedValue(undefined);
const mockOuterPosition = vi.fn().mockResolvedValue({ x: 100, y: 100 });
const mockOnMoved = vi.fn().mockResolvedValue(() => {});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    outerPosition: mockOuterPosition,
    startDragging: mockStartDragging,
    onMoved: mockOnMoved,
  }),
}));

import { OrbView } from "./OrbView";

if (typeof window !== "undefined" && typeof window.PointerEvent === "undefined") {
  (window as unknown as { PointerEvent: typeof MouseEvent }).PointerEvent = window.MouseEvent;
}

describe("OrbView click vs drag behavior", () => {
  beforeEach(() => {
    mockInvoke.mockClear();
    mockStartDragging.mockClear();
    mockOuterPosition.mockClear();
    mockOnMoved.mockClear();
  });

  it("toggles console window on click (< 4px movement) without startDragging", async () => {
    render(<OrbView />);
    const orb = screen.getByTestId("orb-root");

    fireEvent.pointerDown(orb, { button: 0, clientX: 36, clientY: 36, screenX: 200, screenY: 200, pointerId: 1 });
    fireEvent.pointerMove(orb, { clientX: 37, clientY: 37, screenX: 201, screenY: 201, pointerId: 1 });
    fireEvent.pointerUp(orb, { clientX: 37, clientY: 37, screenX: 201, screenY: 201, pointerId: 1 });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("toggle_console_window");
    });
    expect(mockStartDragging).not.toHaveBeenCalled();
  });

  it("calls native startDragging and disables click-through on drag (>= 4px movement)", async () => {
    render(<OrbView />);
    const orb = screen.getByTestId("orb-root");

    fireEvent.pointerDown(orb, { button: 0, clientX: 36, clientY: 36, screenX: 200, screenY: 200, pointerId: 1 });
    fireEvent.pointerMove(orb, { clientX: 46, clientY: 46, screenX: 210, screenY: 210, pointerId: 1 });

    await waitFor(() => {
      expect(mockStartDragging).toHaveBeenCalledTimes(1);
    });
    expect(mockInvoke).not.toHaveBeenCalledWith("toggle_console_window");
  });
});
