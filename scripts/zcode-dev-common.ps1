<#
.SYNOPSIS
    Windows process hygiene shared by startdev.ps1 and startprod.ps1.

.DESCRIPTION
    The product orchestration (build, launch, HMR, hot restart, health checks) lives
    in the cross-platform Node entries scripts\dev-web.mjs and scripts\prod-web.mjs.
    This file only owns what cannot be done portably: finding the ZCode processes that
    hold our ports and stopping them. Every stop is scoped to this repository - a
    process is ours only when its name is a zcode-* binary, its command line references
    this checkout, or its image lives under native\target. Foreign listeners are
    reported with their image path, command line and the ports they hold, and left
    running instead of being killed.
#>

Set-StrictMode -Version 3.0

$script:ZCodeOwnedProcessNames = @('zcode-server', 'zcode-host', 'zcode-shell')

function Write-ZCodeStep {
    param([string]$Message)
    [Console]::Out.WriteLine("[zcode] $Message")
}

function Stop-ZCodeFail {
    param([string]$Message)
    throw $Message
}

function Get-ZCodeRequiredCommand {
    param([string]$Name, [string]$Why)
    $command = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $command) { Stop-ZCodeFail "$Name is not on PATH but it is required to $Why" }
    if ($command.Source -match '\.ps1$') {
        # Start-Process and & cannot exec a .ps1 shim; prefer the matching .cmd/.exe.
        $alternative = Get-Command "$Name.cmd" -ErrorAction SilentlyContinue
        if ($alternative -and $alternative.Source) { return $alternative.Source }
    }
    return $command.Source
}

function Get-ZCodePortOwnerRows {
    param([int[]]$Ports)
    $rows = @()
    foreach ($port in $Ports) {
        $connections = @(Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue)
        foreach ($connection in $connections) {
            $rows += [pscustomobject]@{ Port = [int]$port; ProcessId = [int]$connection.OwningProcess }
        }
    }
    return @($rows)
}

function Get-ZCodePortOwnerPids {
    param([int[]]$Ports)
    return @((Get-ZCodePortOwnerRows -Ports $Ports | ForEach-Object { $_.ProcessId }) | Sort-Object -Unique)
}

function Resolve-ZCodeProcessOwnership {
    param([int[]]$Pids, [string]$RepoRoot)
    $root = $RepoRoot.TrimEnd('\', '/')
    $patterns = @([regex]::Escape($root), [regex]::Escape($root.Replace('\', '/')))
    $rows = @()
    foreach ($processId in $Pids) {
        if ($processId -le 4) { continue }
        $info = Get-CimInstance Win32_Process -Filter "ProcessId = $processId" -ErrorAction SilentlyContinue
        if (-not $info) { continue }
        $name = [System.IO.Path]::GetFileNameWithoutExtension([string]$info.Name)
        $commandLine = [string]$info.CommandLine
        $ownedByCommandLine = $false
        foreach ($pattern in $patterns) {
            if ($commandLine -and $commandLine -match $pattern) { $ownedByCommandLine = $true; break }
        }
        $rows += [pscustomobject]@{
            ProcessId      = $processId
            Name           = [string]$info.Name
            ExecutablePath = [string]$info.ExecutablePath
            CommandLine    = $commandLine
            Mine           = (($script:ZCodeOwnedProcessNames -contains $name) -or $ownedByCommandLine)
        }
    }
    return $rows
}

function Get-ZCodeStalePids {
    param([string]$RepoRoot, [int[]]$Ports)
    $candidates = @(Get-ZCodePortOwnerPids -Ports $Ports)
    $targetRoot = Join-Path $RepoRoot 'native\target'
    foreach ($process in @(Get-Process -ErrorAction SilentlyContinue)) {
        $path = $null
        try { $path = $process.Path } catch { $path = $null }
        if ($path -and $path.StartsWith($targetRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $candidates += [int]$process.Id
        }
    }
    return Resolve-ZCodeProcessOwnership -Pids @($candidates | Where-Object { $_ -gt 4 } | Sort-Object -Unique) -RepoRoot $RepoRoot
}

function Wait-ZCodePortReleased {
    param([int]$Port, [int]$TimeoutSeconds = 10)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (-not @(Get-NetTCPConnection -State Listen -LocalPort $Port -ErrorAction SilentlyContinue).Count) {
            return $true
        }
        Start-Sleep -Milliseconds 150
    }
    return $false
}

function Stop-ZCodeProcessTree {
    param([int]$ProcessId)
    foreach ($child in @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $ProcessId" -ErrorAction SilentlyContinue)) {
        Stop-ZCodeProcessTree -ProcessId ([int]$child.ProcessId)
    }
    Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue
}

function Describe-ZCodeForeignProcess {
    param([pscustomobject]$Row, [int[]]$HeldPorts = @())
    $details = @("pid $($Row.ProcessId) $($Row.Name)")
    if ($Row.ExecutablePath) { $details += "path: $($Row.ExecutablePath)" }
    if ($Row.CommandLine) { $details += "command line: $($Row.CommandLine)" }
    if ($HeldPorts.Count -gt 0) { $details += "listening on port(s) $($HeldPorts -join ', ')" }
    return ($details -join '; ')
}

function Stop-ZCodeStaleProcesses {
    param([string]$RepoRoot, [int[]]$Ports)
    $rows = @(Get-ZCodeStalePids -RepoRoot $RepoRoot -Ports $Ports)
    if ($rows.Count -eq 0) {
        Write-ZCodeStep "ports $($Ports -join ', ') are free"
        return
    }
    # 修复说明：此前对外部占用进程只报 pid 和进程名，既不说出被占的是哪个端口，
    # 也不给可执行文件路径与命令行，运维无法判断该停哪个服务还是换端口。
    # 现按 pid 汇总其监听端口，并把路径/命令行一并写进提示与最终报错。
    $portsByPid = @{}
    foreach ($owner in @(Get-ZCodePortOwnerRows -Ports $Ports)) {
        if (-not $portsByPid.ContainsKey($owner.ProcessId)) { $portsByPid[$owner.ProcessId] = @() }
        $portsByPid[$owner.ProcessId] += $owner.Port
    }
    $foreign = @()
    $foreignDescriptions = @()
    foreach ($row in $rows) {
        # 注意：PowerShell 的 if 表达式赋值会把单元素数组展开成标量（@() 包裹也会被
        # 语句输出枚举拆开），StrictMode 下再取 .Count 就会抛错，因此这里用普通语句组装。
        $held = $portsByPid[[int]$row.ProcessId]
        $heldPorts = @()
        if ($held) { $heldPorts = @($held | Sort-Object -Unique) }
        if (-not $row.Mine) {
            $foreign += $row
            $description = Describe-ZCodeForeignProcess -Row $row -HeldPorts $heldPorts
            $foreignDescriptions += $description
            $portNote = if ($heldPorts.Count -gt 0) { "port(s) $($heldPorts -join ', ') " } else { '' }
            Write-ZCodeStep "${portNote}held by a process outside this repository: $description"
            continue
        }
        Write-ZCodeStep "stopping previous ZCode process pid $($row.ProcessId) ($($row.Name))"
        Stop-ZCodeProcessTree -ProcessId ([int]$row.ProcessId)
    }
    if ($foreign.Count -gt 0) {
        Stop-ZCodeFail ('Refusing to kill processes that do not belong to this repository: ' +
            ($foreignDescriptions -join '; ') +
            '. Stop them yourself or pass a different -ApiPort/-WebPort/-Port.')
    }
    foreach ($port in $Ports) {
        if (-not (Wait-ZCodePortReleased -Port $port)) {
            Stop-ZCodeFail "port $port is still in use after stopping the previous ZCode processes"
        }
    }
}

function Invoke-ZCodeNodeScript {
    param([string]$Node, [string]$ScriptPath, [string[]]$Arguments)
    Write-ZCodeStep "node $([System.IO.Path]::GetFileName($ScriptPath)) $($Arguments -join ' ')"
    & $Node $ScriptPath @Arguments
    return $LASTEXITCODE
}
