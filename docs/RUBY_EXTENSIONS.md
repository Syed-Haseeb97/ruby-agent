# Ruby Assistant: Extension & MCP Manifest Specification (`ruby.extension.json`)

**Status:** Design Document (Milestone M8 / Phase 9 Architecture)  
**Standard:** Extends Model Context Protocol (MCP) server integration with declaratively defined extensions inspired by Gemini CLI extension architecture.

---

## 1. Background & Motivation
In Gemini CLI (`@google/gemini-cli`), modular functionality is packaged via `gemini.extension.json` manifests. This allows third-party tools, custom prompt hooks, skills, and MCP servers to be installed and managed as self-contained bundles.

Ruby Assistant extends this concept for Windows desktop operations, unifying:
1. Native MCP Stdio/SSE server definitions.
2. Capability permissions and approval mode requirements.
3. Operating root confinements (Drive D: residency enforcement).
4. Custom skills and system prompt augmentations.

---

## 2. Manifest Schema (`ruby.extension.json`)

```json
{
  "$schema": "https://rubyagent.dev/schemas/v1/extension.json",
  "name": "ruby-git-sentinel",
  "version": "1.0.0",
  "description": "Git repository operations and safety branch checkpointing",
  "author": "Ruby Community",
  "license": "Apache-2.0",
  "entrypoint": "bin/sentinel.exe",
  "mcpServers": {
    "git-tools": {
      "command": "git",
      "args": ["status", "--porcelain"],
      "transport": "stdio",
      "env": {
        "GIT_TERMINAL_PROMPT": "0"
      }
    }
  },
  "capabilities": {
    "requires_filesystem": true,
    "allowed_roots_only": true,
    "requires_network": false,
    "requires_screen_capture": false,
    "requires_elevation": false
  },
  "policy": {
    "default_approval_mode": "auto_edit",
    "forbidden_tools": ["git_push_force", "git_clean_destructive"],
    "rate_limit_per_minute": 60
  },
  "contextFiles": [
    "RUBY.md"
  ]
}
```

---

## 3. Lifecycle & Sandboxing
- **Discovery**: Scans `%LOCALAPPDATA%\Ruby\extensions\` and project `.ruby\extensions\`.
- **Validation**:
  - Rejects extensions with absolute paths outside Drive D: or `%LOCALAPPDATA%\Ruby`.
  - Rejects undeclared tools or unauthorized network elevation.
- **MCP Registration**: Spawned via `ruby-mcp::StdioMcpClient` with bounded timeouts and pipe isolation.
- **Fail-Closed**: If an extension crashes, health checks isolate the failure without crashing the core agent loop.
