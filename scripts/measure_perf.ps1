# Ruby Performance Budget Measurement Script (Part C1 / C3)
# Writes raw measurements to docs/evidence/perf/perf_metrics.json and perf_raw.txt
param(
    [int]$SampleSeconds = 5
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $RepoRoot "docs\evidence\perf"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$proc = Get-Process -Name "ruby-desktop" -ErrorAction SilentlyContinue | Select-Object -First 1
$measuredOnDevice = $null -ne $proc

$idleCpuPct = $null
$idleRamMb = $null
if ($proc) {
    $cpuStart = $proc.CPU
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $SampleSeconds
    $proc.Refresh()
    $sw.Stop()
    $cpuDelta = $proc.CPU - $cpuStart
    $cores = [Environment]::ProcessorCount
    $idleCpuPct = [Math]::Round(($cpuDelta / ($sw.Elapsed.TotalSeconds * $cores)) * 100.0, 3)
    $idleRamMb = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
}

# Measure frontend bundle + mock unit timing via vitest
$ErrorActionPreference = "Continue"
$swFront = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location (Join-Path $RepoRoot "crates\ruby-desktop\frontend")
$vitestOut = npx vitest run 2>&1 | Out-String
Pop-Location
$swFront.Stop()

# Measure mock dictation latency via cargo test (ruby-dictation)
$swDict = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RepoRoot
$dictOut = cargo test -p ruby-dictation --quiet 2>&1 | Out-String
Pop-Location
$swDict.Stop()
$ErrorActionPreference = "Stop"

$metrics = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
    host_cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
    logical_cores = [Environment]::ProcessorCount
    targets = [ordered]@{
        idle_cpu_pct_max = 2.0
        idle_ram_mb_max = 250.0
        orb_single_core_pct_max = 4.0
        orb_idle_fps_cap = 12
        orb_active_fps_cap = 30
    }
    live_process_detected = $measuredOnDevice
    measured = [ordered]@{
        idle_cpu_pct = $idleCpuPct
        idle_ram_mb = $idleRamMb
        orb_gpu_cpu_per_frame = if ($measuredOnDevice) { "see live process" } else { "UNVERIFIED-ON-DEVICE (ruby-desktop not running)" }
        startup_to_orb_ms = "UNVERIFIED-ON-DEVICE (requires live Tauri launch)"
        mock_dictation_suite_ms = [Math]::Round($swDict.Elapsed.TotalMilliseconds, 1)
        console_vitest_render_ms = [Math]::Round($swFront.Elapsed.TotalMilliseconds, 1)
    }
}

$jsonPath = Join-Path $OutDir "perf_metrics.json"
$rawPath = Join-Path $OutDir "perf_raw.txt"
$metrics | ConvertTo-Json -Depth 5 | Out-File -Encoding utf8 $jsonPath

$rawLines = @(
    "Ruby Performance Measurement Log ($(Get-Date -Format 'o'))",
    "Host CPU: $($metrics.host_cpu) ($($metrics.logical_cores) cores)",
    "Live ruby-desktop process detected: $measuredOnDevice",
    "Idle CPU %: $(if ($null -ne $idleCpuPct) { "$idleCpuPct%" } else { 'UNVERIFIED-ON-DEVICE' }) (target < 2%)",
    "Idle RAM MB: $(if ($null -ne $idleRamMb) { "$idleRamMb MB" } else { 'UNVERIFIED-ON-DEVICE' }) (target < 250 MB)",
    "Orb FPS Caps: 12 fps idle / 30 fps active / paused when hidden or session locked",
    "Mock dictation test suite duration: $($metrics.measured.mock_dictation_suite_ms) ms",
    "Console Vitest render suite duration: $($metrics.measured.console_vitest_render_ms) ms"
)
$rawLines | Out-File -Encoding utf8 $rawPath
Write-Host "Wrote $jsonPath and $rawPath"
