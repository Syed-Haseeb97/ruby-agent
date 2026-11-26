import React, { useState } from "react";

interface CodeBlockProps {
  language: string;
  code: string;
}

const CodeBlock: React.FC<CodeBlockProps> = ({ language, code }) => {
  const [copied, setCopied] = useState(false);

  const handleCopy = () => {
    if (navigator?.clipboard?.writeText) {
      navigator.clipboard.writeText(code).catch(() => {});
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div
      data-testid="markdown-code-block"
      style={{
        border: "1px solid var(--border-hairline)",
        borderRadius: "0.75rem",
        backgroundColor: "var(--bg-canvas)",
        margin: "0.5rem 0",
        overflow: "hidden",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          padding: "0.25rem 0.75rem",
          borderBottom: "1px solid var(--border-hairline)",
          backgroundColor: "var(--bg-surface)",
          fontFamily: "var(--font-mono)",
          fontSize: "11px",
          color: "var(--text-muted)",
        }}
      >
        <span>{language || "code"}</span>
        <button
          type="button"
          onClick={handleCopy}
          aria-label="Copy code"
          style={{
            border: "1px solid var(--border-hairline)",
            borderRadius: "9999px",
            backgroundColor: "var(--bg-surface)",
            color: "var(--text-primary)",
            padding: "0.125rem 0.625rem",
            fontFamily: "var(--font-mono)",
            fontSize: "10px",
            cursor: "pointer",
          }}
        >
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre
        data-testid="code-scroll-container"
        style={{
          margin: 0,
          padding: "0.75rem",
          overflowX: "auto",
          fontFamily: "var(--font-mono)",
          fontSize: "12px",
          lineHeight: 1.5,
          color: "var(--text-primary)",
          whiteSpace: "pre",
        }}
      >
        <code>{code}</code>
      </pre>
    </div>
  );
};

function renderInline(text: string): React.ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
      return (
        <code
          key={idx}
          style={{
            fontFamily: "var(--font-mono)",
            fontSize: "0.875em",
            backgroundColor: "var(--bg-canvas)",
            border: "1px solid var(--border-hairline)",
            borderRadius: "0.25rem",
            padding: "0 0.25rem",
          }}
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return <strong key={idx}>{part.slice(2, -2)}</strong>;
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

export const ConsoleMarkdown: React.FC<{ content: string }> = React.memo(({ content }) => {
  // Split fenced code blocks first
  const segments: Array<{ kind: "text" | "code"; lang?: string; body: string }> = [];
  const fenceRe = /```([a-zA-Z0-9_-]*)\r?\n([\s\S]*?)```/g;
  let lastIdx = 0;
  let match: RegExpExecArray | null;

  while ((match = fenceRe.exec(content)) !== null) {
    if (match.index > lastIdx) {
      segments.push({ kind: "text", body: content.slice(lastIdx, match.index) });
    }
    segments.push({ kind: "code", lang: match[1] || "text", body: match[2] });
    lastIdx = fenceRe.lastIndex;
  }
  if (lastIdx < content.length) {
    segments.push({ kind: "text", body: content.slice(lastIdx) });
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "0.375rem", wordBreak: "break-word" }}>
      {segments.map((seg, sIdx) => {
        if (seg.kind === "code") {
          return <CodeBlock key={sIdx} language={seg.lang || "code"} code={seg.body} />;
        }

        const lines = seg.body.split(/\r?\n/);
        const nodes: React.ReactNode[] = [];
        let i = 0;

        while (i < lines.length) {
          const line = lines[i];
          const trimmed = line.trim();

          if (!trimmed) {
            i++;
            continue;
          }

          // Headings
          if (trimmed.startsWith("### ")) {
            nodes.push(
              <h3 key={i} style={{ fontFamily: "var(--font-display)", fontSize: "1.15rem", margin: "0.25rem 0 0" }}>
                {renderInline(trimmed.slice(4))}
              </h3>
            );
            i++;
            continue;
          }
          if (trimmed.startsWith("## ")) {
            nodes.push(
              <h2 key={i} style={{ fontFamily: "var(--font-display)", fontSize: "1.3rem", margin: "0.35rem 0 0" }}>
                {renderInline(trimmed.slice(3))}
              </h2>
            );
            i++;
            continue;
          }
          if (trimmed.startsWith("# ")) {
            nodes.push(
              <h1 key={i} style={{ fontFamily: "var(--font-display)", fontSize: "1.5rem", margin: "0.4rem 0 0" }}>
                {renderInline(trimmed.slice(2))}
              </h1>
            );
            i++;
            continue;
          }

          // Markdown table
          if (trimmed.startsWith("|") && i + 1 < lines.length && lines[i + 1].trim().startsWith("|")) {
            const tableLines: string[] = [];
            while (i < lines.length && lines[i].trim().startsWith("|")) {
              tableLines.push(lines[i].trim());
              i++;
            }
            const parseRow = (row: string) =>
              row
                .slice(1, row.endsWith("|") ? -1 : undefined)
                .split("|")
                .map((c) => c.trim());
            const headers = parseRow(tableLines[0]);
            const bodyRows = tableLines.slice(2).map(parseRow);
            nodes.push(
              <div key={`tbl-${i}`} style={{ overflowX: "auto", margin: "0.25rem 0" }}>
                <table
                  style={{
                    borderCollapse: "collapse",
                    width: "100%",
                    fontSize: "12px",
                    border: "1px solid var(--border-hairline)",
                  }}
                >
                  <thead>
                    <tr style={{ backgroundColor: "var(--bg-canvas)" }}>
                      {headers.map((h, hi) => (
                        <th
                          key={hi}
                          style={{
                            border: "1px solid var(--border-hairline)",
                            padding: "0.35rem 0.5rem",
                            textAlign: "left",
                            fontFamily: "var(--font-mono)",
                            fontSize: "11px",
                          }}
                        >
                          {renderInline(h)}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {bodyRows.map((row, ri) => (
                      <tr key={ri}>
                        {row.map((cell, ci) => (
                          <td
                            key={ci}
                            style={{
                              border: "1px solid var(--border-hairline)",
                              padding: "0.35rem 0.5rem",
                            }}
                          >
                            {renderInline(cell)}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
            continue;
          }

          // Unordered list
          if (trimmed.startsWith("- ") || trimmed.startsWith("* ")) {
            const items: string[] = [];
            while (
              i < lines.length &&
              (lines[i].trim().startsWith("- ") || lines[i].trim().startsWith("* "))
            ) {
              items.push(lines[i].trim().slice(2));
              i++;
            }
            nodes.push(
              <ul key={`ul-${i}`} style={{ margin: "0.15rem 0", paddingLeft: "1.25rem" }}>
                {items.map((it, ii) => (
                  <li key={ii}>{renderInline(it)}</li>
                ))}
              </ul>
            );
            continue;
          }

          // Ordered list
          if (/^\d+\.\s+/.test(trimmed)) {
            const items: string[] = [];
            while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
              items.push(lines[i].trim().replace(/^\d+\.\s+/, ""));
              i++;
            }
            nodes.push(
              <ol key={`ol-${i}`} style={{ margin: "0.15rem 0", paddingLeft: "1.25rem" }}>
                {items.map((it, ii) => (
                  <li key={ii}>{renderInline(it)}</li>
                ))}
              </ol>
            );
            continue;
          }

          nodes.push(
            <p key={i} style={{ margin: 0, lineHeight: 1.55 }}>
              {renderInline(line)}
            </p>
          );
          i++;
        }

        return <React.Fragment key={sIdx}>{nodes}</React.Fragment>;
      })}
    </div>
  );
});
