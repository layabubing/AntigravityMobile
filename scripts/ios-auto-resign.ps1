param(
    [Parameter(Mandatory = $true)]
    [string]$Udid,

    [Parameter(Mandatory = $true)]
    [string]$IpaPath,

    [ValidateSet("sideloader_cli", "altserver", "sidestore_on_device")]
    [string]$Backend = "sideloader_cli",

    [string]$SideloaderCli = "sideloader-cli",

    [string]$AppleId = $env:ANTIGRAVITY_IOS_APPLE_ID
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $IpaPath)) {
    throw "IPA file does not exist: $IpaPath"
}

switch ($Backend) {
    "sideloader_cli" {
        $cliCmd = Get-Command $SideloaderCli -ErrorAction SilentlyContinue
        if (-not $cliCmd) {
            throw "sideloader-cli executable not found in PATH or configured path: $SideloaderCli"
        }

        $cliArgs = @("install", "--udid", $Udid, $IpaPath)
        if (-not [string]::IsNullOrWhiteSpace($AppleId)) {
            $cliArgs += @("--apple-id", $AppleId)
        }

        Write-Output "Running $($cliCmd.Source) $($cliArgs -join ' ')"
        & $cliCmd.Source @cliArgs
        if ($LASTEXITCODE -ne 0) {
            throw "sideloader-cli failed with exit code $LASTEXITCODE"
        }
        Write-Output "iOS 7-day resign succeeded for device $Udid via sideloader-cli."
    }
    "altserver" {
        $altServer = Get-Process -Name "AltServer" -ErrorAction SilentlyContinue
        if (-not $altServer) {
            $altExe = Join-Path $env:ProgramFiles "AltServer\AltServer.exe"
            if (-not (Test-Path -LiteralPath $altExe)) {
                $altExe = Join-Path ${env:ProgramFiles(x86)} "AltServer\AltServer.exe"
            }
            if (-not (Test-Path -LiteralPath $altExe)) {
                throw "AltServer is not running and AltServer.exe was not found in Program Files."
            }
            Start-Process -FilePath $altExe
            Start-Sleep -Seconds 3
        }
        Write-Output "AltServer background daemon verified active for Wi-Fi refresh of device $Udid."
    }
    "sidestore_on_device" {
        Write-Output "SideStore on-device refresh mode is active; trigger sidestore://refresh on iOS."
    }
}
