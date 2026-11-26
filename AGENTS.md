> **Design Source of Truth**: [`docs/DESIGN.md`](file:///D:/projects/ruby-agent/docs/DESIGN.md) is the single design source of truth for all Ruby UI, theme, typography, orb, and motion rules.

# Agent Instructions & Codebase Navigation Guide

> **MANDATORY CONTEXT-SAVING RULE FOR ALL AGENTS**:
> **DO NOT** read through all raw Rust/TypeScript source files to understand architecture, types, or dependencies.
> This repository is fully indexed with **Graphify** (`graphify-out/`). The entire codebase (3,040 nodes, 6,648 edges, 138 communities) is pre-computed into graph structures and a community wiki.

---

## 1. Quick Navigation: Read These Before Source Code

1. **Architecture & Overview**: Read [`graphify-out/GRAPH_REPORT.md`](file:///D:/projects/ruby-agent/graphify-out/GRAPH_REPORT.md)
   - Plain-language architectural summary, God nodes, community clusters, and cross-cutting dependencies.
2. **Community Wiki (Fastest Context)**: Read [`graphify-out/wiki/index.md`](file:///D:/projects/ruby-agent/graphify-out/wiki/index.md)
   - 148 concise markdown articles for each architectural cluster (e.g. `MissionSupervisor`, `ProgressTracker`, `TelegramAdapter`, `ProviderChain`).
   - Reading one wiki article (~150 tokens) replaces scanning dozens of files (~15,000 tokens).
3. **Interactive Diagrams**:
   - Callflow & Architecture: [`graphify-out/ruby-agent-callflow.html`](file:///D:/projects/ruby-agent/graphify-out/ruby-agent-callflow.html)
   - Full 3D Force Graph: [`graphify-out/graph.html`](file:///D:/projects/ruby-agent/graphify-out/graph.html)

---

## 2. Instant Targeted CLI Queries (Zero Context Waste)

Use the pre-installed `graphify` CLI directly from terminal:

- **Semantic / Concept Search**:
  ```powershell
  graphify query "How does MissionSupervisor execute a mission step?"
  graphify query "Where is audio ring buffer implemented?"
  ```
- **Inspect Specific Node / Type / Function**:
  ```powershell
  graphify explain "ProgressTracker"
  graphify explain "MissionSupervisor"
  ```
- **Trace Relationships Between Components**:
  ```powershell
  graphify path "TelegramAdapter" "crates/ruby-core/src/progress.rs::ProgressReader" --undirected
  ```

---

## 3. Maintenance Rule

After adding, deleting, or modifying source files in any session:
```powershell
graphify update .
```
This re-runs AST extraction (fast, takes ~3s, zero API cost) and keeps `graph.json`, `graph.html`, and `wiki/` up to date for the next agent.
