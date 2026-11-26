import { useEffect, useRef, useState, type ReactNode } from "react";
import { CornerDownLeft, Search } from "lucide-react";

export type PaletteItem = {
  label: string;
  group: string;
  shortcut?: string;
  icon?: ReactNode;
  run: () => void;
};

export default function CommandPalette({
  items,
  onClose,
}: {
  items: PaletteItem[];
  onClose: () => void;
}) {
  const [q, setQ] = useState("");
  const [i, setI] = useState(0);
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => ref.current?.focus(), []);

  const list = items.filter(
    (x) =>
      x.label.toLowerCase().includes(q.toLowerCase()) ||
      x.group.toLowerCase().includes(q.toLowerCase())
  );
  const go = (n: number) => {
    list[n]?.run();
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command Palette"
      className="fixed inset-0 z-50 grid place-items-start justify-center bg-black/55 pt-[14vh] backdrop-blur-[3px]"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="float-shadow rise w-[540px] max-w-[92vw] overflow-hidden rounded-2xl border border-line-strong bg-elevated"
      >
        <div className="flex items-center gap-2.5 border-b border-line px-4">
          <Search size={15} className="shrink-0 text-muted" />
          <input
            ref={ref}
            value={q}
            placeholder="Type a command or search…"
            onChange={(e) => {
              setQ(e.target.value);
              setI(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setI((i + 1) % Math.max(list.length, 1));
              }
              if (e.key === "ArrowUp") {
                e.preventDefault();
                setI((i + list.length - 1) % Math.max(list.length, 1));
              }
              if (e.key === "Enter") go(i);
            }}
            className="w-full bg-transparent py-3.5 text-[14px] text-fg outline-none placeholder:text-muted"
          />
          <kbd className="rounded border border-line bg-surface px-1.5 py-0.5 font-mono text-[10px] text-muted">
            ESC
          </kbd>
        </div>
        <div className="max-h-[340px] overflow-y-auto p-1.5">
          {list.map((x, n) => (
            <button
              key={x.label}
              type="button"
              onMouseEnter={() => setI(n)}
              onClick={() => go(n)}
              className={`flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-[13px] transition ${
                n === i ? "bg-fg/[0.08] text-fg" : "text-fg-soft"
              }`}
            >
              {x.icon && <span className="shrink-0 text-muted">{x.icon}</span>}
              <span className="flex-1 truncate">{x.label}</span>
              <span className="text-[11px] text-muted/75">{x.group}</span>
              {x.shortcut ? (
                <kbd className="rounded border border-line bg-surface px-1.5 py-0.5 font-mono text-[10px] text-muted">
                  {x.shortcut.replace(/⌘/g, "Ctrl+")}
                </kbd>
              ) : (
                n === i && <CornerDownLeft size={13} className="text-muted" />
              )}
            </button>
          ))}
          {!list.length && (
            <div className="px-3 py-6 text-center text-[13px] text-muted">No matching commands</div>
          )}
        </div>
      </div>
    </div>
  );
}
