# Manual orphan check for the running app (docs/testing.md, Phase 1 item 6).
#
#   .\scripts\check-orphans.ps1 snapshot   # record every descendant of agent-organizer.exe
#   (stop a session / quit the app / End task in Task Manager)
#   .\scripts\check-orphans.ps1 check      # report which recorded processes are still alive
#
# Excludes WebView2 processes (msedgewebview2.exe), which belong to the window, not to sessions.
param([Parameter(Mandatory)][ValidateSet("snapshot", "check")][string]$Mode)

$state = Join-Path $env:TEMP "agent-organizer-orphans.json"

function Get-Descendants([int]$RootId, $All) {
    $children = $All | Where-Object { $_.ParentProcessId -eq $RootId }
    foreach ($child in $children) {
        $child
        Get-Descendants $child.ProcessId $All
    }
}

if ($Mode -eq "snapshot") {
    $all = Get-CimInstance Win32_Process
    $apps = $all | Where-Object { $_.Name -eq "agent-organizer.exe" }
    if (-not $apps) { throw "agent-organizer.exe is not running" }
    $tree = foreach ($app in $apps) { Get-Descendants $app.ProcessId $all }
    $tree = $tree | Where-Object { $_.Name -ne "msedgewebview2.exe" } |
        Select-Object ProcessId, Name, @{ n = "Created"; e = { $_.CreationDate.ToString("o") } }
    $tree | ConvertTo-Json | Set-Content $state
    $tree | Format-Table -AutoSize
    "Recorded $(@($tree).Count) session processes to $state"
} else {
    $recorded = @(Get-Content $state | ConvertFrom-Json)
    $alive = foreach ($p in $recorded) {
        $now = Get-CimInstance Win32_Process -Filter "ProcessId=$($p.ProcessId)"
        # Same PID and creation time = the same process (guards against PID reuse).
        if ($now -and $now.CreationDate.ToString("o") -eq $p.Created) { $p }
    }
    if ($alive) {
        "ORPHANS: $(@($alive).Count) of $($recorded.Count) recorded processes are still running:"
        $alive | Format-Table -AutoSize
        exit 1
    }
    "OK: none of the $($recorded.Count) recorded processes are running."
}
