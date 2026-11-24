# Graphify Knowledge Graph Rule

This project has a pre-built Graphify knowledge graph at `graphify-out/`.

## Mandatory Guidelines
1. Before scanning or reading raw source code files to understand architecture or components, query the graph or navigate `graphify-out/wiki/index.md` and `graphify-out/GRAPH_REPORT.md`.
2. Use the `graphify` CLI for instant targeted lookups:
   - `graphify query "<question>"` for natural-language concept search
   - `graphify explain "<Symbol>"` for symbol definitions, file locations, line numbers, and callers/callees
   - `graphify path "<from>" "<to>" --undirected` for connection paths
3. Keep the graph current after making file changes:
   - Run `graphify update .` to update `graphify-out/` without LLM cost.
