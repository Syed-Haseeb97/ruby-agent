import { useCallback, useRef, useState } from 'react'
import {
  artifactCode,
  authDiffLines,
  seedArtifacts,
  seedChanges,
  seedTerminals,
  seedTranscripts,
  tasks as seedTasks,
  testArtifactCode,
  testDiffLines,
  type Artifact,
  type Block,
  type Change,
  type Message,
  type Task,
} from '../data/mock'

const uid = () => Math.random().toString(36).slice(2)

export function useAgent() {
  const [tasks, setTasks] = useState<Task[]>(seedTasks)
  const [transcripts, setTranscripts] = useState(seedTranscripts)
  const [changesByTask, setChangesByTask] = useState<Record<string, Change[]>>(seedChanges)
  const [artifactsByTask, setArtifactsByTask] = useState<Record<string, Artifact[]>>(seedArtifacts)
  const [terminalsByTask, setTerminalsByTask] = useState<Record<string, string[]>>(seedTerminals)
  const [activeId, setActiveId] = useState<string>('home')
  const [runningId, setRunningId] = useState<string | null>(null)
  const [tick, setTick] = useState(0)
  const cancel = useRef(false)
  const approval = useRef<((ok: boolean) => void) | null>(null)

  const newTask = useCallback(() => {
    setActiveId('home')
    return 'home'
  }, [])

  const stop = useCallback(() => {
    cancel.current = true
    approval.current?.(false)
  }, [])

  const resolveApproval = useCallback((ok: boolean) => {
    approval.current?.(ok)
  }, [])

  const decideChange = useCallback(
    (file: string, decision: 'accepted' | 'reverted') => {
      setChangesByTask((prev) => ({
        ...prev,
        [activeId]: (prev[activeId] ?? []).map((c) =>
          c.file === file ? { ...c, decision: c.decision === decision ? undefined : decision } : c,
        ),
      }))
    },
    [activeId],
  )

  const runTerminalCommand = useCallback(
    (cmd: string) => {
      const trimmed = cmd.trim()
      if (!trimmed) return
      if (trimmed === 'clear') {
        setTerminalsByTask((prev) => ({ ...prev, [activeId]: [] }))
        return
      }
      const responses: Record<string, string[]> = {
        help: ['Available mock commands: ls, git status, pnpm test, clear'],
        ls: ['package.json  README.md  src/  tsconfig.json  vitest.config.ts'],
        'git status': [
          'On branch feat/session-expiry',
          'Changes not staged for commit:',
          '  modified:   src/server/auth.ts',
          '  modified:   src/server/auth.test.ts',
        ],
        'pnpm test': [
          ' RUN  v2.1.8 /northwind-api',
          ' ✓ src/server/auth.test.ts (6 tests) 114ms',
          ' Test Files  1 passed (1) · Tests  6 passed (6)',
        ],
      }
      const out = responses[trimmed] ?? [`zsh: simulated shell — executed "${trimmed}" (exit 0)`]
      setTerminalsByTask((prev) => ({
        ...prev,
        [activeId]: [...(prev[activeId] ?? []), `$ ${trimmed}`, ...out],
      }))
    },
    [activeId],
  )

  const send = useCallback(
    async (prompt: string, modelName = 'Sonnet 4.5') => {
      if (runningId) return
      let id = activeId
      if (id === 'home') {
        id = uid()
        const title =
          prompt.replace(/^\/\w+\s*/, '').replace(/@[\w./-]+/g, '').trim().slice(0, 32) ||
          'New session'
        setTasks((t) => [
          { id, title, group: 'Today', status: 'running', branch: 'feat/session-expiry' },
          ...t,
        ])
        setTranscripts((m) => ({ ...m, [id]: [] }))
        setChangesByTask((c) => ({ ...c, [id]: [] }))
        setArtifactsByTask((a) => ({ ...a, [id]: [] }))
        setActiveId(id)
      } else {
        setTasks((ts) => ts.map((t) => (t.id === id ? { ...t, status: 'running' } : t)))
      }
      cancel.current = false
      setRunningId(id)
      setTerminalsByTask((prev) => ({ ...prev, [id]: ['$ session started'] }))
      const aid = uid()
      const patch = (fn: (b: Block[]) => Block[]) =>
        setTranscripts((m) => ({
          ...m,
          [id]: (m[id] ?? []).map((x) => (x.id === aid ? { ...x, blocks: fn(x.blocks) } : x)),
        }))
      setTranscripts((m) => ({
        ...m,
        [id]: [
          ...(m[id] ?? []),
          { id: uid(), role: 'user', blocks: [{ type: 'text', text: prompt }] } as Message,
          { id: aid, role: 'assistant', model: modelName, blocks: [] },
        ],
      }))
      const sleep = (ms: number) =>
        new Promise<void>((res, rej) =>
          setTimeout(() => (cancel.current ? rej(new Error('stopped')) : res()), ms),
        )
      let n = 0
      const add = (b: Block) => {
        patch((bs) => [...bs, b])
        return n++
      }
      const set = (i: number, fn: (b: Block) => Block) => patch((bs) => bs.map((b, j) => (j === i ? fn(b) : b)))
      const term = (l: string) =>
        setTerminalsByTask((prev) => ({ ...prev, [id]: [...(prev[id] ?? []), l] }))
      const stream = async (text: string) => {
        const i = add({ type: 'text', text: '' })
        for (let c = 0; c < text.length; c += 4) {
          await sleep(18)
          set(i, () => ({ type: 'text', text: text.slice(0, c + 4) }))
        }
      }
      const tool = async (
        kind: 'read' | 'edit' | 'run' | 'search',
        title: string,
        detail: string,
        meta: string,
        preview: string,
        ms = 850,
      ) => {
        const i = add({ type: 'tool', kind, title, detail, meta, preview, state: 'running' })
        await sleep(ms)
        set(i, (b) => ({ ...(b as Extract<Block, { type: 'tool' }>), state: 'done' }))
      }
      const items = [
        'Inspect auth middleware',
        'Add expiry & revoke check',
        'Add expired-token test',
        'Run Vitest auth suite',
      ]
      const check = (doneUpTo: number) =>
        ({
          type: 'checklist',
          items: items.map((label, k) => ({
            label,
            state: k < doneUpTo ? 'done' : k === doneUpTo ? 'doing' : 'todo',
          })),
        }) as Block
      try {
        const th = add({ type: 'thinking', text: '', done: false })
        const thought =
          'Check `session.expiresAt <= Date.now()` in `requireAuth`, revoke stale sessions, then verify with Vitest.'
        for (let c = 0; c < thought.length; c += 5) {
          await sleep(18)
          set(th, () => ({ type: 'thinking', text: thought.slice(0, c + 5), done: false }))
        }
        set(th, (b) => ({
          ...(b as Extract<Block, { type: 'thinking' }>),
          done: true,
          duration: '1.4s',
        }))
        const cl = add(check(0))
        await tool(
          'search',
          'Search',
          'verifySession',
          '4 matches',
          'src/server/auth.ts:22  const session = await verifySession(token)\nsrc/server/session.ts:14  export async function verifySession(token: string)',
          600,
        )
        await tool(
          'read',
          'Read',
          'src/server/auth.ts',
          '34 lines',
          '18 | export async function requireAuth(req: Request) {\n22 |   const session = await verifySession(token)\n23 |   return session.user\n24 | }',
          500,
        )
        set(cl, () => check(1))
        await tool(
          'edit',
          'Edit',
          'src/server/auth.ts',
          '+6 -2',
          'Added expiry guard and revokeSession(session.id) before 401.',
          600,
        )
        add({
          type: 'diff',
          file: 'src/server/auth.ts',
          add: 6,
          del: 2,
          lines: authDiffLines,
        })
        setChangesByTask((prev) => ({
          ...prev,
          [id]: [{ file: 'src/server/auth.ts', add: 6, del: 2, status: 'modified', lines: authDiffLines }],
        }))
        setArtifactsByTask((prev) => ({
          ...prev,
          [id]: [{ file: 'src/server/auth.ts', language: 'TypeScript', code: artifactCode }],
        }))
        set(cl, () => check(2))
        await sleep(420)
        await tool(
          'edit',
          'Edit',
          'src/server/auth.test.ts',
          '+16 -2',
          'Added expired-token regression test.',
          500,
        )
        add({
          type: 'diff',
          file: 'src/server/auth.test.ts',
          add: 16,
          del: 2,
          lines: testDiffLines,
        })
        setChangesByTask((prev) => ({
          ...prev,
          [id]: [
            { file: 'src/server/auth.ts', add: 6, del: 2, status: 'modified', lines: authDiffLines },
            { file: 'src/server/auth.test.ts', add: 16, del: 2, status: 'modified', lines: testDiffLines },
          ],
        }))
        setArtifactsByTask((prev) => ({
          ...prev,
          [id]: [
            { file: 'src/server/auth.ts', language: 'TypeScript', code: artifactCode },
            { file: 'src/server/auth.test.ts', language: 'TypeScript', code: testArtifactCode },
          ],
        }))
        set(cl, () => check(3))
        const ap = add({
          type: 'approval',
          command: 'pnpm test --run auth',
          state: 'pending',
        })
        const ok = await new Promise<boolean>((res) => (approval.current = res))
        approval.current = null
        if (cancel.current) throw new Error('stopped')
        set(ap, (b) => ({ ...(b as Extract<Block, { type: 'approval' }>), state: ok ? 'allowed' : 'denied' }))
        if (ok) {
          const lines = ['✓ src/server/auth.test.ts (6 passed · 118ms)']
          term('$ pnpm test --run auth')
          const ti = add({
            type: 'terminal',
            command: 'pnpm test --run auth',
            exitCode: 0,
            lines: [],
          })
          for (let k = 0; k < lines.length; k++) {
            await sleep(280)
            term(lines[k])
            set(ti, (prev) => ({
              ...(prev as Extract<Block, { type: 'terminal' }>),
              lines: lines.slice(0, k + 1),
            }))
          }
          set(cl, () => check(4))
          await stream(
            'Expired tokens now return `401` and revoke the stale session. All 6 tests pass.',
          )
        } else {
          await stream(
            'Skipped running tests. Edits are ready to review.',
          )
        }
        setTasks((ts) =>
          ts.map((t) => (t.id === id ? { ...t, status: 'review' } : t)),
        )
      } catch {
        patch((bs) => [...bs, { type: 'text', text: 'Stopped.' }])
        setTasks((ts) => ts.map((t) => (t.id === id ? { ...t, status: 'done' } : t)))
      } finally {
        setRunningId(null)
        setTick((x) => x + 1)
      }
    },
    [activeId, runningId],
  )

  return {
    tasks,
    transcripts,
    activeId,
    setActiveId,
    runningId,
    changes: changesByTask[activeId] ?? [],
    artifacts: artifactsByTask[activeId] ?? [],
    terminal: terminalsByTask[activeId] ?? ['$ ready'],
    send,
    stop,
    newTask,
    resolveApproval,
    decideChange,
    runTerminalCommand,
    tick,
  }
}
