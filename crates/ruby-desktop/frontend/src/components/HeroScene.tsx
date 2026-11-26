import { useEffect, useRef } from "react";

type Particle = {
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  shape: "circle" | "diamond" | "plus";
  tone: "accent" | "indigo" | "fg";
  alpha: number;
  angle: number;
  spin: number;
};

const TARGET_FPS = 30;
const FRAME_INTERVAL_MS = 1000 / TARGET_FPS;

export default function HeroScene({ paused = false }: { paused?: boolean }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sceneRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const scene = sceneRef.current;
    if (!canvas || !scene) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = 0;
    let height = 0;
    let raf = 0;
    let lastFrameTime = 0;
    const pointer = { x: -9999, y: -9999, active: false, nx: 0, ny: 0 };

    const motionQuery =
      typeof window !== "undefined" && typeof window.matchMedia === "function"
        ? window.matchMedia("(prefers-reduced-motion: reduce)")
        : null;

    const shouldStop = () =>
      paused ||
      (typeof document !== "undefined" && document.hidden) ||
      Boolean(motionQuery?.matches);

    const shapes: Particle["shape"][] = ["circle", "diamond", "plus"];
    const tones: Particle["tone"][] = ["accent", "indigo", "fg", "fg"];
    const particles: Particle[] = [];

    const seedParticles = () => {
      particles.length = 0;
      const count = Math.min(46, Math.max(24, Math.floor((width * height) / 22000)));
      for (let i = 0; i < count; i++) {
        particles.push({
          x: Math.random() * width,
          y: Math.random() * height,
          vx: (Math.random() - 0.5) * 0.28,
          vy: -0.18 - Math.random() * 0.35,
          size: 2 + Math.random() * 3.2,
          shape: shapes[i % shapes.length],
          tone: tones[i % tones.length],
          alpha: 0.22 + Math.random() * 0.42,
          angle: Math.random() * Math.PI * 2,
          spin: (Math.random() - 0.5) * 0.012,
        });
      }
    };

    const resize = () => {
      const rect = canvas.parentElement?.getBoundingClientRect();
      if (!rect) return;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      width = rect.width;
      height = rect.height;
      canvas.width = Math.max(1, Math.floor(width * dpr));
      canvas.height = Math.max(1, Math.floor(height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      seedParticles();
    };

    resize();
    const ro = new ResizeObserver(resize);
    if (canvas.parentElement) ro.observe(canvas.parentElement);

    const onMove = (e: PointerEvent) => {
      if (shouldStop()) return;
      const rect = canvas.getBoundingClientRect();
      pointer.x = e.clientX - rect.left;
      pointer.y = e.clientY - rect.top;
      pointer.active =
        pointer.x >= 0 && pointer.x <= rect.width && pointer.y >= 0 && pointer.y <= rect.height;
      if (rect.width && rect.height) {
        pointer.nx = (pointer.x / rect.width - 0.5) * 2;
        pointer.ny = (pointer.y / rect.height - 0.5) * 2;
        scene.style.setProperty("--px", `${(pointer.nx * 14).toFixed(1)}px`);
        scene.style.setProperty("--py", `${(pointer.ny * 14).toFixed(1)}px`);
      }
    };

    const onLeave = () => {
      pointer.active = false;
      scene.style.setProperty("--px", "0px");
      scene.style.setProperty("--py", "0px");
    };

    window.addEventListener("pointermove", onMove, { passive: true });
    window.addEventListener("pointerleave", onLeave);

    const readColors = () => {
      const isLight =
        document.documentElement.classList.contains("light") ||
        (!document.documentElement.classList.contains("dark") &&
          window.matchMedia?.("(prefers-color-scheme: light)").matches);
      return isLight
        ? {
            accent: "210, 96, 60",
            indigo: "99, 102, 241",
            fg: "39, 39, 42",
            lineAlpha: 0.11,
          }
        : {
            accent: "224, 122, 95",
            indigo: "129, 140, 248",
            fg: "236, 236, 242",
            lineAlpha: 0.13,
          };
    };

    const drawFrame = () => {
      ctx.clearRect(0, 0, width, height);
      const c = readColors();
      const cx = width * 0.5;
      const cy = height * 0.46;

      for (let i = 0; i < particles.length; i++) {
        const p = particles[i];
        p.x += p.vx;
        p.y += p.vy;
        p.angle += p.spin;

        if (pointer.active) {
          const dx = p.x - pointer.x;
          const dy = p.y - pointer.y;
          const distSq = dx * dx + dy * dy;
          const radius = 135;
          if (distSq < radius * radius && distSq > 1) {
            const dist = Math.sqrt(distSq);
            const force = ((radius - dist) / radius) * 0.55;
            p.x += (dx / dist) * force * 2.2;
            p.y += (dy / dist) * force * 2.2;
          }
        }

        if (p.y < -16) {
          p.y = height + 16;
          p.x = Math.random() * width;
        }
        if (p.x < -16) p.x = width + 16;
        if (p.x > width + 16) p.x = -16;
      }

      const linkDist = 128;
      for (let i = 0; i < particles.length; i++) {
        const a = particles[i];
        for (let j = i + 1; j < particles.length; j++) {
          const b = particles[j];
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const d2 = dx * dx + dy * dy;
          if (d2 < linkDist * linkDist) {
            const d = Math.sqrt(d2);
            const midX = (a.x + b.x) * 0.5 - cx;
            const midY = (a.y + b.y) * 0.5 - cy;
            const centerFade = Math.min(1, Math.hypot(midX, midY) / 210);
            const alpha = (1 - d / linkDist) * c.lineAlpha * (0.35 + 0.65 * centerFade);
            ctx.strokeStyle = `rgba(${c.fg}, ${alpha.toFixed(3)})`;
            ctx.lineWidth = 0.8;
            ctx.beginPath();
            ctx.moveTo(a.x, a.y);
            ctx.lineTo(b.x, b.y);
            ctx.stroke();
          }
        }
      }

      for (let i = 0; i < particles.length; i++) {
        const p = particles[i];
        const rgb = p.tone === "accent" ? c.accent : p.tone === "indigo" ? c.indigo : c.fg;
        const centerFade = Math.min(1, Math.hypot(p.x - cx, p.y - cy) / 180);
        const a = p.alpha * (0.35 + 0.65 * centerFade);

        ctx.save();
        ctx.translate(p.x, p.y);
        ctx.rotate(p.angle);
        ctx.fillStyle = `rgba(${rgb}, ${a.toFixed(3)})`;
        ctx.strokeStyle = `rgba(${rgb}, ${Math.min(1, a * 1.25).toFixed(3)})`;
        ctx.lineWidth = 1.1;

        if (p.shape === "circle") {
          ctx.beginPath();
          ctx.arc(0, 0, p.size * 0.72, 0, Math.PI * 2);
          ctx.fill();
        } else if (p.shape === "diamond") {
          const s = p.size * 1.05;
          ctx.beginPath();
          ctx.moveTo(0, -s);
          ctx.lineTo(s, 0);
          ctx.lineTo(0, s);
          ctx.lineTo(-s, 0);
          ctx.closePath();
          ctx.stroke();
        } else {
          const s = p.size * 1.05;
          ctx.beginPath();
          ctx.moveTo(-s, 0);
          ctx.lineTo(s, 0);
          ctx.moveTo(0, -s);
          ctx.lineTo(0, s);
          ctx.stroke();
        }
        ctx.restore();
      }
    };

    const stopLoop = () => {
      if (raf) {
        cancelAnimationFrame(raf);
        raf = 0;
      }
    };

    const tick = (now: number) => {
      if (shouldStop()) {
        raf = 0;
        return;
      }
      if (now - lastFrameTime >= FRAME_INTERVAL_MS) {
        lastFrameTime = now;
        drawFrame();
      }
      raf = requestAnimationFrame(tick);
    };

    const startLoop = () => {
      if (shouldStop()) {
        stopLoop();
        return;
      }
      if (!raf) {
        lastFrameTime = 0;
        raf = requestAnimationFrame(tick);
      }
    };

    const onVisibilityOrMotionChange = () => {
      if (shouldStop()) {
        stopLoop();
      } else {
        startLoop();
      }
    };

    document.addEventListener("visibilitychange", onVisibilityOrMotionChange);
    motionQuery?.addEventListener("change", onVisibilityOrMotionChange);

    startLoop();

    return () => {
      stopLoop();
      ro.disconnect();
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerleave", onLeave);
      document.removeEventListener("visibilitychange", onVisibilityOrMotionChange);
      motionQuery?.removeEventListener("change", onVisibilityOrMotionChange);
    };
  }, [paused]);

  return (
    <div
      ref={sceneRef}
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 overflow-hidden select-none"
      style={{ ["--px" as string]: "0px", ["--py" as string]: "0px" }}
    >
      <div className="hero-aurora absolute inset-0" />
      <div className="hero-grid absolute inset-0" />
      <div className="hero-horizon absolute inset-x-[-20%] bottom-[-18%] h-[56%]" />

      <div
        className="absolute top-[45%] left-1/2 -translate-x-1/2 -translate-y-1/2 transition-transform duration-500 ease-out"
        style={{
          transform: "translate3d(calc(-50% + var(--px) * -0.45), calc(-50% + var(--py) * -0.45), 0)",
        }}
      >
        <div className="orbit-slow relative size-[540px] rounded-full border border-dashed border-fg/[0.08]">
          <span className="absolute -top-1.5 left-1/2 size-3 -translate-x-1/2 rounded-full border border-accent/60 bg-elevated shadow-[0_0_14px_var(--accent)]" />
          <span className="absolute bottom-[14%] left-[8%] size-2 rounded-full bg-accent-2/80 shadow-[0_0_12px_var(--accent-2)]" />
        </div>
      </div>

      <div
        className="absolute top-[45%] left-1/2 -translate-x-1/2 -translate-y-1/2 transition-transform duration-500 ease-out"
        style={{
          transform: "translate3d(calc(-50% + var(--px) * -0.25), calc(-50% + var(--py) * -0.25), 0)",
        }}
      >
        <div className="orbit-reverse relative size-[740px] rounded-full border border-fg/[0.055]">
          <span className="absolute top-1/2 -right-1.5 size-2.5 -translate-y-1/2 rotate-45 border border-accent-2/70 bg-elevated" />
          <span className="absolute top-[12%] left-[22%] size-2 rounded-full bg-accent/70" />
        </div>
      </div>

      <canvas ref={canvasRef} className="absolute inset-0 h-full w-full" />

      <div
        className="float-a absolute top-[13%] left-[9%] hidden sm:block"
        style={{
          transform: "translate3d(calc(var(--px) * 0.9), calc(var(--py) * 0.9), 0)",
        }}
      >
        <div className="card-shadow relative grid size-16 rotate-12 place-items-center rounded-2xl border border-line-strong bg-elevated/55 backdrop-blur-md">
          <div className="absolute inset-1.5 rounded-xl border border-accent/25" />
          <svg
            width="28"
            height="28"
            viewBox="0 0 28 28"
            fill="none"
            className="spin-slow text-accent"
          >
            <path
              d="M14 2.5L24.5 8.5V19.5L14 25.5L3.5 19.5V8.5L14 2.5Z"
              stroke="currentColor"
              strokeWidth="1.25"
              strokeOpacity="0.85"
            />
            <path
              d="M14 2.5V14M14 14L24.5 8.5M14 14L3.5 8.5M14 14V25.5"
              stroke="currentColor"
              strokeWidth="1"
              strokeOpacity="0.45"
            />
          </svg>
        </div>
      </div>

      <div
        className="float-b absolute top-[15%] right-[10%] hidden sm:block"
        style={{
          transform: "translate3d(calc(var(--px) * -1.05), calc(var(--py) * 0.8), 0)",
        }}
      >
        <div className="relative grid size-20 place-items-center">
          <div className="absolute inset-0 rounded-full bg-accent-2/15 blur-xl" />
          <svg width="72" height="72" viewBox="0 0 72 72" fill="none" className="spin-slower">
            <circle
              cx="36"
              cy="36"
              r="28"
              stroke="currentColor"
              className="text-fg/15"
              strokeWidth="1"
              strokeDasharray="3 4"
            />
            <ellipse
              cx="36"
              cy="36"
              rx="28"
              ry="11"
              transform="rotate(-28 36 36)"
              stroke="var(--accent-2)"
              strokeOpacity="0.6"
              strokeWidth="1.15"
            />
            <ellipse
              cx="36"
              cy="36"
              rx="28"
              ry="11"
              transform="rotate(34 36 36)"
              stroke="var(--accent)"
              strokeOpacity="0.55"
              strokeWidth="1.15"
            />
            <circle cx="36" cy="36" r="4.5" fill="var(--accent-2)" fillOpacity="0.85" />
          </svg>
        </div>
      </div>

      <div
        className="float-c absolute bottom-[16%] left-[12%] hidden md:block"
        style={{
          transform: "translate3d(calc(var(--px) * 0.7), calc(var(--py) * -0.85), 0)",
        }}
      >
        <div className="card-shadow flex items-center gap-2.5 rounded-2xl border border-line-strong bg-elevated/60 px-3.5 py-2.5 backdrop-blur-md -rotate-6">
          <span className="size-2 rounded-full bg-add shadow-[0_0_8px_var(--add)]" />
          <div className="space-y-1.5">
            <div className="h-1.5 w-14 rounded-full bg-fg/25" />
            <div className="h-1.5 w-9 rounded-full bg-accent/55" />
          </div>
        </div>
      </div>

      <div
        className="float-a absolute right-[12%] bottom-[17%] hidden md:block"
        style={{
          animationDelay: "-3.5s",
          transform: "translate3d(calc(var(--px) * -0.8), calc(var(--py) * -0.7), 0)",
        }}
      >
        <div className="card-shadow relative grid size-14 -rotate-12 place-items-center rounded-2xl border border-line-strong bg-elevated/55 backdrop-blur-md">
          <svg width="26" height="26" viewBox="0 0 26 26" fill="none" className="text-accent-2">
            <polygon
              points="13,2 23,13 13,24 3,13"
              stroke="currentColor"
              strokeWidth="1.2"
              strokeOpacity="0.85"
            />
            <line
              x1="3"
              y1="13"
              x2="23"
              y2="13"
              stroke="currentColor"
              strokeWidth="1"
              strokeOpacity="0.4"
            />
            <line
              x1="13"
              y1="2"
              x2="13"
              y2="24"
              stroke="currentColor"
              strokeWidth="1"
              strokeOpacity="0.4"
            />
          </svg>
        </div>
      </div>
    </div>
  );
}
