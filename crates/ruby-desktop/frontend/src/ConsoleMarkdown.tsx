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
      className="my-2 overflow-hidden rounded-xl border border-line bg-surface"
    >
      <div className="flex items-center justify-between border-b border-line bg-elevated px-3 py-1 font-mono text-[11px] text-muted">
        <span>{language || "code"}</span>
        <button
          type="button"
          onClick={handleCopy}
          aria-label="Copy code"
          className="cursor-pointer rounded-full border border-line bg-surface px-2.5 py-0.5 font-mono text-[10px] text-fg transition-colors hover:border-line-strong hover:text-accent"
        >
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre
        data-testid="code-scroll-container"
        style={{ overflowX: "auto" }}
        className="m-0 overflow-x-auto whitespace-pre p-3 font-mono text-xs leading-relaxed text-fg"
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
          className="rounded border border-line bg-surface px-1 font-mono text-[0.875em] text-accent"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return (
        <strong key={idx} className="font-semibold text-fg">
          {part.slice(2, -2)}
        </strong>
      );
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
    <div className="flex flex-col gap-1.5 break-words text-fg-soft">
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
              <h3 key={i} className="mt-1 mb-0 font-sans text-[1.15rem] font-semibold tracking-tight text-fg">
                {renderInline(trimmed.slice(4))}
              </h3>
            );
            i++;
            continue;
          }
          if (trimmed.startsWith("## ")) {
            nodes.push(
              <h2 key={i} className="mt-1.5 mb-0 font-sans text-[1.3rem] font-semibold tracking-tight text-fg">
                {renderInline(trimmed.slice(3))}
              </h2>
            );
            i++;
            continue;
          }
          if (trimmed.startsWith("# ")) {
            nodes.push(
              <h1 key={i} className="mt-1.5 mb-0 font-sans text-[1.5rem] font-semibold tracking-tight text-fg">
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
              <div key={`tbl-${i}`} className="my-1 overflow-x-auto">
                <table className="w-full border-collapse border border-line text-xs">
                  <thead>
                    <tr className="bg-surface">
                      {headers.map((h, hi) => (
                        <th
                          key={hi}
                          className="border border-line px-2 py-1.5 text-left font-mono text-[11px] font-medium text-fg"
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
                            className="border border-line px-2 py-1.5 text-fg-soft"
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
              <ul key={`ul-${i}`} className="my-0.5 list-disc pl-5 text-fg-soft">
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
              <ol key={`ol-${i}`} className="my-0.5 list-decimal pl-5 text-fg-soft">
                {items.map((it, ii) => (
                  <li key={ii}>{renderInline(it)}</li>
                ))}
              </ol>
            );
            continue;
          }

          nodes.push(
            <p key={i} className="m-0 leading-[1.55] text-fg-soft">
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
