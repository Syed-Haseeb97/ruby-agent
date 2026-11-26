# Ruby API Skills Smoke Test
# Hits each manifest's smoke_url once and writes docs/evidence/apis/smoke.json
# Records status, latency_ms, and ok/dead; or UNVERIFIED if offline / no network.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ManifestDir = Join-Path $RepoRoot "skills\apis"
$OutDir = Join-Path $RepoRoot "docs\evidence\apis"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutFile = Join-Path $OutDir "smoke.json"

$manifests = Get-ChildItem -Path $ManifestDir -Filter "*.toml" | Sort-Object Name
$results = @()

foreach ($file in $manifests) {
    $raw = Get-Content -Path $file.FullName -Raw
    $id = if ($raw -match '(?m)^id\s*=\s*"([^"]+)"') { $Matches[1] } else { $file.BaseName }
    $smokeUrl = if ($raw -match '(?m)^smoke_url\s*=\s*"([^"]+)"') { $Matches[1] } else { $null }

    if ([string]::IsNullOrWhiteSpace($smokeUrl)) {
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $null
            status = "UNVERIFIED"
            http_status = $null
            latency_ms = $null
            error = "Missing smoke_url in manifest"
        }
        continue
    }

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $resp = Invoke-WebRequest -Uri $smokeUrl -Method Get -Headers @{
            "Accept" = "application/json"
            "User-Agent" = "RubyAssistant-Smoke/0.1"
        } -TimeoutSec 8 -UseBasicParsing
        $sw.Stop()
        $ct = $resp.Headers["Content-Type"]
        $isJson = ($ct -and $ct -match "json")
        $state = if ($resp.StatusCode -ge 200 -and $resp.StatusCode -lt 300 -and $isJson) { "ok" } else { "dead" }
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $smokeUrl
            status = $state
            http_status = [int]$resp.StatusCode
            latency_ms = [int64]$sw.ElapsedMilliseconds
            content_type = $ct
        }
    }
    catch {
        $sw.Stop()
        $msg = $_.Exception.Message
        $statusCode = $null
        if ($_.Exception.Response) {
            try { $statusCode = [int]$_.Exception.Response.StatusCode } catch {}
        }
        $isOffline = ($null -eq $statusCode) -and ($msg -match "Unable to connect|NameResolutionFailure|No such host|timed out|could not be resolved|ConnectFailure|offline|SSL")
        $state = if ($isOffline) { "UNVERIFIED" } else { "dead" }
        $results += [ordered]@{
            id = $id
            file = $file.Name
            smoke_url = $smokeUrl
            status = $state
            http_status = $statusCode
            latency_ms = [int64]$sw.ElapsedMilliseconds
            error = $msg
        }
    }
}

# Explicit check for Nager.Date India (IN) coverage
$nagerInUrl = "https://date.nager.at/api/v3/PublicHolidays/2026/IN"
$swIn = [System.Diagnostics.Stopwatch]::StartNew()
try {
    $respIn = Invoke-WebRequest -Uri $nagerInUrl -Method Get -Headers @{
        "Accept" = "application/json"
        "User-Agent" = "RubyAssistant-Smoke/0.1"
    } -TimeoutSec 8 -UseBasicParsing
    $swIn.Stop()
    $ctIn = $respIn.Headers["Content-Type"]
    $rawIn = ($respIn.Content | Out-String).Trim()
    $isEmptyIn = [string]::IsNullOrWhiteSpace($rawIn) -or $rawIn -eq "[]"
    if ($isEmptyIn) {
        $results += [ordered]@{
            id = "nager_date_in"
            file = "nager_date.toml"
            smoke_url = $nagerInUrl
            status = "no_data_for_IN"
            http_status = [int]$respIn.StatusCode
            latency_ms = [int64]$swIn.ElapsedMilliseconds
            content_type = $ctIn
            note = "no_data_for_IN"
        }
    } else {
        $isJsonIn = ($ctIn -and $ctIn -match "json")
        $stateIn = if ($respIn.StatusCode -ge 200 -and $respIn.StatusCode -lt 300 -and $isJsonIn) { "ok" } else { "dead" }
        $results += [ordered]@{
            id = "nager_date_in"
            file = "nager_date.toml"
            smoke_url = $nagerInUrl
            status = $stateIn
            http_status = [int]$respIn.StatusCode
            latency_ms = [int64]$swIn.ElapsedMilliseconds
            content_type = $ctIn
        }
    }
}
catch {
    $swIn.Stop()
    $msgIn = $_.Exception.Message
    $statusCodeIn = $null
    if ($_.Exception.Response) {
        try { $statusCodeIn = [int]$_.Exception.Response.StatusCode } catch {}
    }
    $isOfflineIn = ($null -eq $statusCodeIn) -and ($msgIn -match "Unable to connect|NameResolutionFailure|No such host|timed out|could not be resolved|ConnectFailure|offline|SSL")
    if ($isOfflineIn) {
        $results += [ordered]@{
            id = "nager_date_in"
            file = "nager_date.toml"
            smoke_url = $nagerInUrl
            status = "UNVERIFIED"
            http_status = $statusCodeIn
            latency_ms = [int64]$swIn.ElapsedMilliseconds
            error = $msgIn
        }
    } elseif ($statusCodeIn -eq 404) {
        $results += [ordered]@{
            id = "nager_date_in"
            file = "nager_date.toml"
            smoke_url = $nagerInUrl
            status = "no_data_for_IN"
            http_status = 404
            latency_ms = [int64]$swIn.ElapsedMilliseconds
            note = "no_data_for_IN"
        }
    } else {
        $results += [ordered]@{
            id = "nager_date_in"
            file = "nager_date.toml"
            smoke_url = $nagerInUrl
            status = "dead"
            http_status = $statusCodeIn
            latency_ms = [int64]$swIn.ElapsedMilliseconds
            error = $msgIn
        }
    }
}

$okCount = @($results | Where-Object { $_.status -eq "ok" }).Count
$deadCount = @($results | Where-Object { $_.status -eq "dead" }).Count
$unverifiedCount = @($results | Where-Object { $_.status -eq "UNVERIFIED" }).Count
$noDataCount = @($results | Where-Object { $_.status -eq "no_data_for_IN" }).Count

$summary = [ordered]@{
    timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
    total = $results.Count
    ok = $okCount
    dead = $deadCount
    unverified = $unverifiedCount
    no_data = $noDataCount
    overall = if ($deadCount -gt 0) { "PARTIAL_OR_DEAD" } elseif ($unverifiedCount -eq $results.Count) { "UNVERIFIED" } else { "OK" }
    results = $results
}

$summary | ConvertTo-Json -Depth 5 | Out-File -Encoding utf8 $OutFile
Write-Host "API smoke complete: total=$($results.Count) ok=$okCount dead=$deadCount no_data=$noDataCount unverified=$unverifiedCount -> $OutFile"
