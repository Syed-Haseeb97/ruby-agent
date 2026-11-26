import { useEffect, useState } from 'react'
import {
  Cpu,
  Moon,
  PanelLeft,
  PanelRight,
  Plus,
  Sun,
} from 'lucide-react'
import Sidebar from './components/Sidebar'
import Chat from './components/Chat'
import Composer from './components/Composer'
import RightPanel, { type Tab } from './components/RightPanel'
import CommandPalette from './components/CommandPalette'
import { useAgent } from './hooks/useAgent'
import { models, workspaces } from './data/mock'

export default function App() {
  const a = useAgent()
  const [left, setLeft] = useState(true)
  const [right, setRight] = useState(false)
  const [tab, setTab] = useState<Tab>('changes')
  const [selectedArtifact, setSelectedArtifact] = useState<string | null>(null)
  const [palette, setPalette] = useState(false)
  const [model, setModel] = useState(models[0])
  const [workspace, setWorkspace] = useState(workspaces[0])
  const [value, setValue] = useState('')
  const [light, setLight] = useState(() => localStorage.getItem('theme') === 'light')

  useEffect(() => {
    document.documentElement.classList.toggle('light', light)
    localStorage.setItem('theme', light ? 'light' : 'dark')
  }, [light])

  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return
      const k = e.key.toLowerCase()
      if (k === 'k') {
        e.preventDefault()
        setPalette((p) => !p)
      }
      if (k === 'b') {
        e.preventDefault()
        setLeft((v) => !v)
      }
      if (k === 'j') {
        e.preventDefault()
        setRight((v) => !v)
      }
      if (k === 'n') {
        e.preventDefault()
        a.newTask()
      }
    }
    window.addEventListener('keydown', h)
    return () => window.removeEventListener('keydown', h)
  }, [a.newTask])

  const messages = a.transcripts[a.activeId] ?? []
  const running = a.runningId === a.activeId
  const task = a.tasks.find((t) => t.id === a.activeId)
  const isHome = !messages.length

  const send = (s: string) => {
    a.send(s, model.short)
  }

  const inspectFile = (file: string) => {
    setSelectedArtifact(file)
    setRight(true)
    setTab('changes')
  }

  const iconBtn = 'rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg'

  return (
    <div className="flex h-full flex-col bg-bg text-fg">
      <div className="flex min-h-0 flex-1">
        {left && (
          <Sidebar
            tasks={a.tasks}
            activeId={a.activeId}
            onSelect={a.setActiveId}
            onNew={a.newTask}
            workspaces={workspaces}
            workspace={workspace}
            onSelectWorkspace={setWorkspace}
            onOpenPalette={() => setPalette(true)}
            light={light}
            onToggleTheme={() => setLight(!light)}
          />
        )}

        <main className="relative flex min-w-0 flex-1 flex-col bg-bg">
          <header className="flex h-12 shrink-0 items-center gap-2 px-3">
            <button
              aria-label="Toggle sidebar"
              title="Sidebar (⌘B)"
              onClick={() => setLeft(!left)}
              className={iconBtn}
            >
              <PanelLeft size={15} />
            </button>

            {!isHome && (
              <h1 className="truncate text-[13px] font-medium text-fg-soft">{task?.title}</h1>
            )}

            <div className="ml-auto flex items-center gap-2">
              <button
                aria-label="Toggle workbench"
                title="Workbench (⌘J)"
                onClick={() => setRight(!right)}
                className={`relative ${iconBtn} ${right ? 'bg-fg/[0.06] text-fg' : ''}`}
              >
                <PanelRight size={15} />
                {!right && a.changes.length > 0 && (
                  <span className="absolute top-1 right-1 size-1.5 rounded-full bg-accent" />
                )}
              </button>
            </div>
          </header>

          <Chat
            messages={messages}
            running={running}
            onApprove={a.resolveApproval}
            onPick={(prompt) => send(prompt)}
            onInspectFile={inspectFile}
            heroComposer={
              <Composer
                centered
                running={!!a.runningId}
                onSend={send}
                onStop={a.stop}
                value={value}
                setValue={setValue}
                model={model}
                onSelectModel={setModel}
              />
            }
          />

          {!isHome && (
            <Composer
              running={!!a.runningId}
              onSend={send}
              onStop={a.stop}
              value={value}
              setValue={setValue}
              model={model}
              onSelectModel={setModel}
            />
          )}
        </main>

        {right && (
          <RightPanel
            tab={tab}
            setTab={setTab}
            changes={a.changes}
            terminal={a.terminal}
            artifacts={a.artifacts}
            selectedArtifact={selectedArtifact}
            onSelectArtifact={setSelectedArtifact}
            onDecideChange={a.decideChange}
            onRunTerminal={a.runTerminalCommand}
            onClose={() => setRight(false)}
          />
        )}
      </div>

      {palette && (
        <CommandPalette
          onClose={() => setPalette(false)}
          items={[
            {
              label: 'New task',
              group: 'Actions',
              shortcut: '⌘N',
              icon: <Plus size={14} />,
              run: a.newTask,
            },
            {
              label: 'Toggle sidebar',
              group: 'Layout',
              shortcut: '⌘B',
              icon: <PanelLeft size={14} />,
              run: () => setLeft((v) => !v),
            },
            {
              label: 'Toggle workbench panel',
              group: 'Layout',
              shortcut: '⌘J',
              icon: <PanelRight size={14} />,
              run: () => setRight((v) => !v),
            },
            {
              label: light ? 'Switch to dark theme' : 'Switch to light theme',
              group: 'Appearance',
              icon: light ? <Moon size={14} /> : <Sun size={14} />,
              run: () => setLight((v) => !v),
            },
            ...models.map((m) => ({
              label: `Use ${m.name} (${m.tag})`,
              group: 'Model',
              icon: <Cpu size={14} />,
              run: () => setModel(m),
            })),
          ]}
        />
      )}
    </div>
  )
}
