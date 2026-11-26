import React, { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";

export interface DiagnosticItem {
  category: string;
  name: string;
  status: "pass" | "warn" | "fail";
  message: string;
  remedy: string | null;
}

export interface DoctorReport {
  overall_status: "pass" | "warn" | "fail";
  items: DiagnosticItem[];
  timestamp_rfc3339: string;
}

interface DoctorModalProps {
  isOpen: boolean;
  onClose: () => void;
}

export const DoctorModal: React.FC<DoctorModalProps> = ({ isOpen, onClose }) => {
  const [report, setReport] = useState<DoctorReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState(false);
  const [optInNetwork, setOptInNetwork] = useState(false);

  useEffect(() => {
    if (isOpen) {
      runDiagnostics();
    }
  }, [isOpen, optInNetwork]);

  const runDiagnostics = async () => {
    setLoading(true);
    try {
      const res = await invoke<DoctorReport>("run_doctor", {
        optInNetwork,
      });
      setReport(res);
    } catch (e) {
      console.error("Doctor error", e);
    } finally {
      setLoading(false);
    }
  };

  const copyMarkdown = () => {
    if (!report) return;
    const lines = [
      `# Ruby Doctor Diagnostic Report (${report.timestamp_rfc3339})`,
      `**Overall Status**: ${report.overall_status.toUpperCase()}\n`,
      `| Category | Check | Status | Details | Remedy |`,
      `| :--- | :--- | :---: | :--- | :--- |`,
    ];
    for (const item of report.items) {
      lines.push(
        `| ${item.category} | ${item.name} | ${item.status.toUpperCase()} | ${item.message} | ${item.remedy || "-"} |`
      );
    }
    navigator.clipboard.writeText(lines.join("\n"));
    setCopied(true);
    setTimeout(() => setCopied(false), 2500);
  };

  if (!isOpen) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Diagnostic Doctor"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm p-4 font-[family-name:var(--font-sans)] text-[var(--text-primary)]"
    >
      <div className="relative w-full max-w-3xl bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-2xl shadow-xl overflow-hidden flex flex-col max-h-[90vh]">
        {/* Header */}
        <div className="bg-[var(--bg-canvas)] px-6 py-5 border-b border-[var(--border-hairline)] flex items-center justify-between">
          <div>
            <div className="flex items-center gap-3">
              <span className="inline-flex items-center gap-2 rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3.5 py-1 font-[family-name:var(--font-mono)] text-[11px] uppercase tracking-wider text-[var(--accent-safe)]">
                Diagnostics & Health
              </span>
              {report && (
                <span
                  className={`inline-flex items-center px-3 py-0.5 rounded-full font-[family-name:var(--font-mono)] text-xs font-semibold ${
                    report.overall_status === "pass"
                      ? "bg-[var(--accent-safe-bg)] text-[var(--accent-safe)] border border-[var(--accent-safe)]"
                      : report.overall_status === "warn"
                      ? "bg-[var(--accent-warn-bg)] text-[var(--accent-warn)] border border-[var(--accent-warn)]"
                      : "bg-[var(--accent-risk-bg)] text-[var(--accent-risk)] border border-[var(--accent-risk)]"
                  }`}
                >
                  SYSTEM: {report.overall_status.toUpperCase()}
                </span>
              )}
            </div>
            <h2 className="font-[family-name:var(--font-display)] text-2xl font-bold mt-2 text-[var(--text-primary)]">
              Ruby System Doctor
            </h2>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={copyMarkdown}
              className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3.5 py-1.5 font-[family-name:var(--font-mono)] text-xs hover:bg-[var(--accent-safe-bg)] transition-colors"
            >
              {copied ? "Copied Markdown!" : "Copy Report"}
            </button>
            <button
              onClick={onClose}
              aria-label="Close Doctor"
              className="rounded-full border border-[var(--border-hairline)] px-3 py-1 font-[family-name:var(--font-mono)] text-xs hover:bg-[var(--accent-safe-bg)] transition-colors"
            >
              ESC / Close
            </button>
          </div>
        </div>

        {/* Options Bar */}
        <div className="px-6 py-2.5 bg-[var(--bg-canvas)] border-b border-[var(--border-hairline)] flex items-center justify-between text-xs font-[family-name:var(--font-mono)]">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={optInNetwork}
              onChange={(e) => setOptInNetwork(e.target.checked)}
              className="w-3.5 h-3.5 accent-[var(--bg-ink)]"
            />
            <span>Include external network ping (api.telegram.org)</span>
          </label>
          <button
            onClick={runDiagnostics}
            disabled={loading}
            className="text-xs font-semibold underline text-[var(--accent-safe)]"
          >
            {loading ? "Inspecting..." : "Re-run Diagnostic"}
          </button>
        </div>

        {/* Diagnostic Items List */}
        <div className="p-6 overflow-y-auto space-y-3 flex-1 bg-[var(--bg-surface)]">
          {loading && !report && (
            <div className="py-12 text-center text-sm font-[family-name:var(--font-mono)] text-[var(--text-muted)]">
              Inspecting system configuration, isolated data paths, and tool chains...
            </div>
          )}

          {report?.items.map((item, idx) => (
            <div
              key={idx}
              className="border border-[var(--border-hairline)] rounded-xl p-3.5 bg-[var(--bg-canvas)] flex items-start justify-between gap-4"
            >
              <div className="flex-1">
                <div className="flex items-center gap-2 mb-1">
                  <span className="font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] font-semibold">
                    {item.category}
                  </span>
                  <span className="text-xs text-[var(--border-hairline)]">•</span>
                  <span className="font-[family-name:var(--font-mono)] text-xs font-bold text-[var(--text-primary)]">
                    {item.name}
                  </span>
                </div>
                <p className="text-xs text-[var(--text-primary)] leading-relaxed">{item.message}</p>
                {item.remedy && (
                  <p className="text-xs text-[var(--accent-warn)] mt-1.5 font-medium">
                    Remedy: {item.remedy}
                  </p>
                )}
              </div>

              {/* Status Badge */}
              <div className="shrink-0">
                <span
                  className={`inline-flex items-center px-2.5 py-1 rounded-full font-[family-name:var(--font-mono)] text-[10px] font-bold ${
                    item.status === "pass"
                      ? "bg-[var(--accent-safe-bg)] text-[var(--accent-safe)] border border-[var(--accent-safe)]"
                      : item.status === "warn"
                      ? "bg-[var(--accent-warn-bg)] text-[var(--accent-warn)] border border-[var(--accent-warn)]"
                      : "bg-[var(--accent-risk-bg)] text-[var(--accent-risk)] border border-[var(--accent-risk)]"
                  }`}
                >
                  {item.status.toUpperCase()}
                </span>
              </div>
            </div>
          ))}
        </div>

        {/* Footer */}
        <div className="bg-[var(--bg-canvas)] px-6 py-4 border-t border-[var(--border-hairline)] flex justify-between items-center text-xs font-[family-name:var(--font-mono)] text-[var(--text-muted)]">
          <span>All inspection tokens, secrets, and keys are 100% sanitized & redacted.</span>
          <button
            onClick={onClose}
            className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-5 py-2 text-xs font-medium hover:opacity-90 transition-opacity"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
};
