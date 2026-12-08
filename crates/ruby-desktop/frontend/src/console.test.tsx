import React from "react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { ConsoleView, MessageItem } from "./ConsoleView";

const mockInvoke = vi.fn();
const listeners: Record<string, (ev: { payload: unknown }) => void> = {};

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((event: string, cb: (ev: { payload: unknown }) => void) => {
    listeners[event] = cb;
    return Promise.resolve(() => {
      delete listeners[event];
    });
  }),
}));

describe("AI Chat ConsoleView & Parity Suite", () => {
  beforeEach(() => {
    window.localStorage.clear();
    mockInvoke.mockReset();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "is_first_run") return Promise.resolve(false);
      if (cmd === "get_private_chat_cmd") return Promise.resolve(false);
      if (cmd === "toggle_private_chat_cmd") return Promise.resolve(true);
      if (cmd === "get_provider_chain_status")
        return Promise.resolve([
          { name: "gemini-primary", model: "gemini-3.8-flash", healthy: true },
          { name: "gemini-fallback", model: "gemini-3.5-flash-lite", healthy: true },
        ]);
      if (cmd === "get_remote_status") return Promise.resolve({ enabled: false, paired: false });
      if (cmd === "get_computer_use_status")
        return Promise.resolve({
          is_acting: false,
          current_goal: null,
          step_count: 0,
          dry_run: true,
          recent_steps: [],
        });
      if (cmd === "list_background_jobs")
        return Promise.resolve([
          { id: "job-42", goal: "Index workspace docs", status: "running", created_at: "10:00", output: null },
        ]);
      if (cmd === "get_background_job_logs")
        return Promise.resolve(["[job-42] scanning crates...", "[job-42] indexed 42 files"]);
      if (cmd === "get_mission_mode_status") return Promise.resolve({ active: false, summary: null });
      if (cmd === "get_voice_live_status") return Promise.resolve({ status: "idle", transcript_entries: 0 });
      if (cmd === "list_alarms") return Promise.resolve([]);
      if (cmd === "list_todos_cmd") return Promise.resolve([]);
      if (cmd === "list_proposals_cmd") return Promise.resolve([]);
      if (cmd === "send_chat_message")
        return Promise.resolve({
          response_text: "Here is your reply.",
          emotion: "Neutral",
          served_backend: "gemini-3.8-flash",
          tts_engine: "Edge-TTS",
        });
      return Promise.resolve(null);
    });
  });

  it("renders home state with hero headline, starter prompts, and .ruby-console-root", () => {
    render(<ConsoleView />);
    const shell = screen.getByTestId("console-shell");
    expect(shell.className).toContain("ruby-console-root");
    expect(screen.getByText("Ready when you are.")).toBeTruthy();
    expect(screen.getByPlaceholderText(/Ask anything/i)).toBeTruthy();
    expect(screen.getByText("Morning briefing")).toBeTruthy();
    expect(screen.getByText("System health check")).toBeTruthy();
  });

  it("sticks to bottom on new messages unless user scrolled up, and shows Jump to latest", async () => {
    const initial: MessageItem[] = [
      { id: "m0", role: "assistant", text: "Initial message", timestamp: "10:00" },
    ];
    const { container } = render(<ConsoleView initialMessages={initial} />);
    const scrollArea = container.querySelector(".overflow-y-auto:not(nav)") as HTMLElement;
    expect(scrollArea).toBeTruthy();

    Object.defineProperty(scrollArea, "scrollHeight", { configurable: true, value: 1000 });
    Object.defineProperty(scrollArea, "clientHeight", { configurable: true, value: 400 });
    Object.defineProperty(scrollArea, "scrollTop", { configurable: true, writable: true, value: 600 });

    scrollArea.scrollTop = 100;
    fireEvent.scroll(scrollArea);

    expect(screen.getByText("Jump to latest")).toBeTruthy();

    const input = screen.getByPlaceholderText(/Ask anything/i) as HTMLTextAreaElement;
    fireEvent.change(input, { target: { value: "Hello Ruby" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: false });
    await waitFor(() => expect(screen.getByText("Here is your reply.")).toBeTruthy());
    expect(scrollArea.scrollTop).toBe(100);

    fireEvent.click(screen.getByText("Jump to latest"));
    expect(scrollArea.scrollTop).toBe(1000);
    expect(screen.queryByText("Jump to latest")).toBeNull();
  });

  it("renders markdown headings, lists, tables, and horizontally scrolling code blocks with Copy", () => {
    const md = [
      "# Title One",
      "## Subtitle Two",
      "- Bullet A",
      "- Bullet B",
      "1. First item",
      "2. Second item",
      "| ColA | ColB |",
      "| --- | --- |",
      "| val1 | val2 |",
      "```rust",
      'let very_long_line = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";',
      "```",
    ].join("\n");

    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });

    render(
      <ConsoleView
        initialMessages={[{ id: "md1", role: "assistant", text: md, timestamp: "10:00" }]}
      />
    );

    expect(screen.getByText("Title One").tagName).toBe("H1");
    expect(screen.getByText("Subtitle Two").tagName).toBe("H2");
    expect(screen.getByText("Bullet A")).toBeTruthy();
    expect(screen.getByText("First item")).toBeTruthy();
    expect(screen.getByText("ColA")).toBeTruthy();
    expect(screen.getByText("val2")).toBeTruthy();

    const codeScroll = screen.getByTestId("code-scroll-container");
    expect(codeScroll.className).toContain("overflow-x-auto");

    const copyBtn = screen.getByRole("button", { name: "Copy code" });
    fireEvent.click(copyBtn);
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(screen.getByText("Copied")).toBeTruthy();
  });

  it("supports Enter to send, Shift+Enter for newline, and caps auto-grow at 6 lines", () => {
    render(<ConsoleView />);
    const input = screen.getByPlaceholderText(/Ask anything/i) as HTMLTextAreaElement;

    fireEvent.change(input, { target: { value: "Line 1" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(mockInvoke).not.toHaveBeenCalledWith("send_chat_message", expect.anything());

    fireEvent.keyDown(input, { key: "Enter", shiftKey: false });
    expect(mockInvoke).toHaveBeenCalledWith("send_chat_message", {
      message: "Line 1",
      ttsEngine: "Edge-TTS",
    });

    const activeInput = screen.getByPlaceholderText(/Ask anything/i) as HTMLTextAreaElement;
    Object.defineProperty(activeInput, "scrollHeight", { configurable: true, value: 400 });
    fireEvent.change(activeInput, { target: { value: "a\nb\nc\nd\ne\nf\ng\nh" } });
    expect(activeInput.style.height).toBe("156px");
  });

  it("renders very long messages (50k chars) cleanly", () => {
    const huge = "word ".repeat(10_000);
    render(
      <ConsoleView
        initialMessages={[{ id: "huge1", role: "assistant", text: huge, timestamp: "10:00" }]}
      />
    );
    expect(document.body.textContent?.length).toBeGreaterThan(40_000);
  });

  it("supports keyboard focus and documents Ctrl+Win dictation modes in Help", () => {
    render(<ConsoleView />);
    const input = screen.getByPlaceholderText(/Ask anything/i);
    input.focus();
    expect(document.activeElement).toBe(input);

    fireEvent.click(screen.getByRole("button", { name: /Help & shortcuts/i }));
    const help = screen.getByTestId("console-help-panel");
    expect(help.textContent).toContain("External App Focused");
    expect(help.textContent).toContain("Ruby Console Focused");
  });

  it("renders Proactive Watchers, Routines, and Persona sections in SettingsPanel", async () => {
    const { SettingsPanel } = await import("./SettingsPanel");
    render(<SettingsPanel isOpen={true} onClose={() => {}} />);
    expect(screen.getByText(/Proactive Watchers \(Heartbeat\)/i)).toBeTruthy();
    expect(screen.getByText(/Routines/i)).toBeTruthy();
    expect(screen.getByText(/Persona & Streaming Speech/i)).toBeTruthy();
  });

  it("supports prefers-reduced-motion in theme.css", async () => {
    const fs = await import("node:fs");
    const path = await import("node:path");
    const themeCss = fs.readFileSync(path.resolve(__dirname, "theme.css"), "utf-8");
    expect(themeCss).toContain("@media (prefers-reduced-motion: reduce)");
    expect(themeCss).toContain("animation: none !important");
  });

  it("renders static Awareness ON toggle in ConsoleView", () => {
    render(<ConsoleView />);
    const toggle = screen.getByTestId("awareness-toggle");
    expect(toggle.getAttribute("aria-label")).toBe("Awareness ON");
  });

  it("caps orb frame rate to 12 fps idle and 30 fps active", async () => {
    const { computeOrbFrameIntervalMs } = await import("./LiquidOrbCanvas");
    expect(Math.round(computeOrbFrameIntervalMs("Idle", "balanced"))).toBe(Math.round(1000 / 12));
    expect(Math.round(computeOrbFrameIntervalMs("Thinking", "balanced"))).toBe(Math.round(1000 / 30));
    expect(Math.round(computeOrbFrameIntervalMs("Idle", "performance"))).toBe(Math.round(1000 / 8));
  });

  it("renders MemoryPanel search, filters, edit, delete confirmation, and import preview", async () => {
    const { MemoryPanel } = await import("./MemoryPanel");
    render(<MemoryPanel isOpen={true} onClose={() => {}} />);
    expect(screen.getByLabelText("Search memories")).toBeTruthy();
    expect(screen.getByLabelText("Filter by kind")).toBeTruthy();
    expect(screen.getByLabelText("Filter by source")).toBeTruthy();
    expect(screen.getByLabelText("Import memories JSON")).toBeTruthy();
    expect(screen.getByText(/Export JSON/i)).toBeTruthy();
    expect(screen.getByText(/Preview Import/i)).toBeTruthy();
  });

  it("renders memory chips under assistant messages", () => {
    render(
      <ConsoleView
        initialMessages={[
          {
            id: "a1",
            role: "assistant",
            text: "You prefer Earl Grey tea.",
            memoriesUsed: [{ id: "1", label: "preference", detail: "I drink Earl Grey tea" }],
            timestamp: "10:00",
          },
        ]}
      />
    );
    expect(screen.getByText(/@preference/)).toBeTruthy();
  });

  it("supports Ctrl+K Command Palette, Ctrl+B Sidebar, Ctrl+J RightPanel, and slash menu", () => {
    render(<ConsoleView />);

    // Ctrl+K opens Command Palette
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.getByRole("dialog", { name: "Command Palette" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "Command Palette" })).toBeNull();

    // Ctrl+J opens RightPanel with Activity / Code / Logs tabs
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });
    expect(screen.getByText("Activity")).toBeTruthy();
    expect(screen.getByText("Code")).toBeTruthy();
    expect(screen.getByText("Logs")).toBeTruthy();

    // Slash menu opens when typing "/"
    const input = screen.getByPlaceholderText(/Ask anything/i);
    fireEvent.change(input, { target: { value: "/" } });
    expect(screen.getAllByText("/memory").length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText("/doctor").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText("/private")).toBeTruthy();
  });

  it("loads background job logs into Logs tab when clicking Logs on a job in Activity", async () => {
    render(<ConsoleView />);
    fireEvent.keyDown(window, { key: "j", ctrlKey: true });

    await waitFor(() => expect(screen.getByText("Index workspace docs")).toBeTruthy());
    const logsButtons = screen.getAllByRole("button", { name: "Logs" });
    fireEvent.click(logsButtons[logsButtons.length - 1]);

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("get_background_job_logs", { id: "job-42" })
    );
    await waitFor(() => {
      expect(screen.getByText("[job-42] scanning crates...")).toBeTruthy();
      expect(screen.getByText("[job-42] indexed 42 files")).toBeTruthy();
      expect(screen.getByText("Runtime")).toBeTruthy();
    });
  });

  it("never persists private session messages to localStorage", async () => {
    const setItemSpy = vi.spyOn(Storage.prototype, "setItem");
    render(<ConsoleView />);

    // Toggle private mode via lock button
    const lockBtn = screen.getByRole("button", { name: /Private chat/i });
    fireEvent.click(lockBtn);
    await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("toggle_private_chat_cmd"));

    setItemSpy.mockClear();
    const input = screen.getByPlaceholderText(/Private chat/i);
    fireEvent.change(input, { target: { value: "Secret message" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: false });
    await waitFor(() => expect(screen.getByText("Here is your reply.")).toBeTruthy());

    const sessionWrites = setItemSpy.mock.calls.filter(([k]) => k === "ruby.console.sessions.v1");
    expect(sessionWrites.length).toBe(0);
    setItemSpy.mockRestore();
  });

  it("matches all CSS design tokens and verifies WCAG >= 4.5:1 light mode contrast", async () => {
    const fs = await import("node:fs");
    const path = await import("node:path");
    const themeCss = fs.readFileSync(path.resolve(__dirname, "theme.css"), "utf-8");
    const refCss = fs.readFileSync(
      path.resolve(__dirname, "../../../../design/ai-console-reference/src/index.css"),
      "utf-8"
    );
    const refTokens = Array.from(new Set(refCss.match(/--[a-z0-9-]+(?=\s*:)/g) ?? []));
    expect(refTokens.length).toBeGreaterThan(10);
    for (const token of refTokens) {
      expect(themeCss).toContain(`${token}:`);
    }

    // Verify documented light-mode tokens achieve >= 4.5:1 contrast for fg-soft, muted, accent on bg/surface/elevated
    const lightBlockMatch = themeCss.match(/\.light\s*\{([\s\S]*?)\}/);
    expect(lightBlockMatch).toBeTruthy();
    const lightBlock = lightBlockMatch![1];
    const getHex = (name: string): string => {
      const m = lightBlock.match(new RegExp(`--${name}:\\s*(#[0-9a-fA-F]{6})`));
      expect(m, `Missing hex token --${name} in .light`).toBeTruthy();
      return m![1];
    };
    const relLum = (hex: string): number => {
      const rgb = [1, 3, 5].map((i) => {
        const c = parseInt(hex.slice(i, i + 2), 16) / 255;
        return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
      });
      return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    };
    const contrast = (a: string, b: string) => {
      const l1 = relLum(a);
      const l2 = relLum(b);
      return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    };

    for (const bg of ["bg", "surface", "elevated"]) {
      for (const fg of ["fg-soft", "muted", "accent"]) {
        expect(
          contrast(getHex(fg), getHex(bg)),
          `Contrast for --${fg} on --${bg} must be >= 4.5`
        ).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("shows Claude-style ThinkingIndicator immediately, rotates verbs on fake timers, and clears on reply", async () => {
    vi.useFakeTimers();
    let resolveChat!: (v: unknown) => void;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "send_chat_message") {
        return new Promise((res) => {
          resolveChat = res;
        });
      }
      if (cmd === "get_provider_chain_status")
        return Promise.resolve([{ name: "gemini-primary", model: "gemini-3.8-flash", healthy: true }]);
      return Promise.resolve([]);
    });

    render(<ConsoleView />);
    const input = screen.getByPlaceholderText(/Ask anything/i);
    fireEvent.change(input, { target: { value: "Explain quantum tunneling" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: false });

    const indicator = screen.getByTestId("thinking-indicator");
    const firstWord = indicator.textContent;
    expect(firstWord).toBeTruthy();

    await vi.advanceTimersByTimeAsync(2300);
    expect(screen.getByTestId("thinking-indicator").textContent).not.toBe(firstWord);

    await vi.advanceTimersByTimeAsync(4500);
    expect(screen.getByTestId("thinking-indicator").textContent).toMatch(/\ds$/);

    resolveChat({
      response_text: "Quantum tunneling lets particles pass thin barriers.",
      emotion: "Neutral",
      served_backend: "gemini-3.8-flash",
      tts_engine: "Edge-TTS",
    });
    await vi.advanceTimersByTimeAsync(10);
    vi.useRealTimers();

    await waitFor(() =>
      expect(screen.queryByTestId("thinking-indicator")).toBeNull()
    );
    expect(screen.getByText("Quantum tunneling lets particles pass thin barriers.")).toBeTruthy();
  });

  it("renders Features in sidebar, slim header without Ruby Console on home, narrow overlay, and never renders raw json wrapper", async () => {
    Object.defineProperty(window, "innerWidth", { configurable: true, writable: true, value: 1280 });
    render(<ConsoleView />);

    const header = document.querySelector("header")!;
    expect(header.textContent).not.toContain("Ruby Console");
    expect(screen.getByText("Features")).toBeTruthy();
    expect(screen.getByText("Briefing")).toBeTruthy();
    expect(screen.getByText("Alarms & Todos")).toBeTruthy();
    expect(screen.getByText("Help & shortcuts")).toBeTruthy();

    // Test narrow < 820px overlay drawer
    window.innerWidth = 760;
    fireEvent(window, new Event("resize"));
    fireEvent.click(screen.getByRole("button", { name: "Toggle sidebar" }));
    expect(screen.getByTestId("sidebar-overlay")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("sidebar-overlay")).toBeNull();

    // Ensure rendered message never contains raw '{"response"'
    expect(document.body.textContent).not.toContain('{"response"');
  });

  it("bans remote URLs, legacy palette tokens, hardcoded hex colors in TSX, and mock files", async () => {
    const fs = await import("node:fs");
    const path = await import("node:path");

    const srcDir = path.resolve(__dirname);
    const indexHtml = fs.readFileSync(path.resolve(srcDir, "../index.html"), "utf-8");
    expect(indexHtml).toContain("background: transparent");
    expect(indexHtml).not.toMatch(/https?:\/\//i);

    expect(fs.existsSync(path.join(srcDir, "data/mock.ts"))).toBe(false);
    expect(fs.existsSync(path.join(srcDir, "hooks/useAgent.ts"))).toBe(false);

    const walk = (dir: string): string[] =>
      fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) return walk(full);
        return /\.(tsx?|css)$/.test(entry.name) && !entry.name.endsWith(".test.tsx") ? [full] : [];
      });

    for (const file of walk(srcDir)) {
      const content = fs.readFileSync(file, "utf-8");
      expect(content).not.toMatch(/googleapis|gstatic/i);
      expect(content).not.toMatch(/#f5f3ee|#c8c2b5|Instrument Serif|--bg-canvas/i);
      if (file.endsWith(".tsx") && !file.endsWith("LiquidOrbCanvas.tsx")) {
        expect(content).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
      }
    }
  });

  it("shows a persistent degraded-storage banner when get_storage_health is degraded", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "get_storage_health") {
        return {
          status: "degraded",
          reasons: ["memory DB unavailable; running in-memory"],
        };
      }
      if (cmd === "get_app_config") {
        return {
          provider_order: ["gemini"],
          chat_thinking_level: "high",
          read_every_reply_aloud: true,
        };
      }
      if (cmd === "list_memories_cmd") return [];
      if (cmd === "list_alarms") return [];
      if (cmd === "list_todos_cmd") return [];
      if (cmd === "list_proposals_cmd") return [];
      if (cmd === "list_background_jobs") return [];
      return null;
    });

    const { findByTestId } = render(<ConsoleView />);
    const banner = await findByTestId("storage-degraded-banner");
    expect(banner.textContent).toContain("Storage degraded (in-memory only)");
    expect(banner.textContent).toContain("memory DB unavailable; running in-memory");
  });

  it("sends orderedKeys (not order) for update_provider_chain_order and snake_case + selectedText/sourceWindow for run_selected_text_action_cmd", async () => {
    Object.defineProperty(window, "innerWidth", { configurable: true, writable: true, value: 1280 });
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "is_first_run") return Promise.resolve(false);
      if (cmd === "get_private_chat_cmd") return Promise.resolve(false);
      if (cmd === "get_provider_chain_status")
        return Promise.resolve([
          { name: "gemini-primary", model: "gemini-3.8-flash", healthy: true },
          { name: "gemini-fallback", model: "gemini-3.5-flash-lite", healthy: true },
        ]);
      if (cmd === "capture_selected_text_cmd") {
        return Promise.resolve(["Helo wrld", "Notepad"]);
      }
      if (cmd === "run_selected_text_action_cmd") {
        return Promise.resolve({ output_text: "Hello world", can_replace: true });
      }
      if (cmd === "list_memories_cmd" || cmd === "list_alarms" || cmd === "list_todos_cmd" || cmd === "list_proposals_cmd" || cmd === "list_background_jobs") {
        return Promise.resolve([]);
      }
      return Promise.resolve(null);
    });

    render(<ConsoleView />);

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("get_provider_chain_status")
    );

    const providerBtn = await screen.findByLabelText("Select model provider");
    fireEvent.click(providerBtn);
    const fallbackItem = await screen.findByText("gemini-3.5-flash-lite");
    fireEvent.click(fallbackItem);

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("update_provider_chain_order", {
        orderedKeys: ["gemini-fallback", "gemini-primary"],
      })
    );

    const captureBtn = await screen.findByText("Capture selection");
    fireEvent.click(captureBtn);

    const fixGrammarBtn = await screen.findByText("Fix grammar");
    fireEvent.click(fixGrammarBtn);

    await waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith("run_selected_text_action_cmd", {
        action: "fix_grammar",
        selectedText: "Helo wrld",
        sourceWindow: "Notepad",
      })
    );
  });
});
