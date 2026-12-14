param(
    [string]$TaskName = "AntigravityMobileBridge",
    [int]$Port = 18790,
    [string]$BridgeExe = (Join-Path $PSScriptRoot "..\bridge\target\release\antigravity-mobile-bridge.exe"),
    [string]$DataDir = (Join-Path $PSScriptRoot "..\bridge\data")
)

$ErrorActionPreference = "Stop"

$resolvedExe = (Resolve-Path -LiteralPath $BridgeExe).Path
$workingDir = Split-Path -Parent $resolvedExe

if (-not (Test-Path -LiteralPath $DataDir)) {
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
}
$resolvedDataDir = (Resolve-Path -LiteralPath $DataDir).Path

$action = New-ScheduledTaskAction `
    -Execute $resolvedExe `
    -WorkingDirectory $workingDir

$trigger = New-ScheduledTaskTrigger -AtLogOn

$settings = New-ScheduledTaskSettingsSet `
    -AllowStartIfOnBatteries `
    -DontStopIfGoingOnBatteries `
    -RestartCount 3 `
    -RestartInterval (New-TimeSpan -Minutes 1) `
    -ExecutionTimeLimit (New-TimeSpan -Days 0)

Register-ScheduledTask `
    -TaskName $TaskName `
    -Action $action `
    -Trigger $trigger `
    -Settings $settings `
    -Description "AntigravityMobile desktop bridge and iOS 7-day auto-resign scheduler" `
    -Force | Out-Null

Write-Output "Registered Windows Scheduled Task: $TaskName"
Write-Output "Executable: $resolvedExe"
Write-Output "Data directory: $resolvedDataDir"

$ruleName = "AntigravityMobile Bridge TCP $Port"
if (-not (Get-NetFirewallRule -DisplayName $ruleName -ErrorAction SilentlyContinue)) {
    try {
        New-NetFirewallRule `
            -DisplayName $ruleName `
            -Direction Inbound `
            -Protocol TCP `
            -LocalPort $Port `
            -Action Allow | Out-Null
        Write-Output "Added Windows Firewall inbound rule for TCP port $Port."
    } catch {
        Write-Warning "Skipping firewall rule creation (run PowerShell as Administrator to add inbound TCP $Port rule): $_"
    }
}
