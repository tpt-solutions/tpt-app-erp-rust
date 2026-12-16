<#
.SYNOPSIS
Starts TPT ERP on this machine: the erp-server, the app with every domain module on, and a sign-in token.

.DESCRIPTION
Builds and starts erp-server from the tpt-erp-rust checkout, starts the app's dev server (trunk) with
tpt-app-erp.dev.toml and every module's feature, mints a development token, copies it to the clipboard and
opens the app in the browser. Press Ctrl+C in this window to stop both servers.

The server secret is made fresh for each run and kept in memory only. Nothing is written to disk except the
logs in the logs folder of this repository.

.PARAMETER ServerPath
The tpt-erp-rust checkout. Defaults to the sibling folder ..\..\tpt-erp-rust.

.PARAMETER Roles
Comma-separated roles on the token. The default covers every domain's screens.

.PARAMETER NoBrowser
Do not open the browser.
#>
param(
    [string]$ServerPath = (Join-Path $PSScriptRoot '..\..\tpt-erp-rust'),
    [string]$Roles = 'admin,accountant,project_manager,foreman,accounts,dockmaster',
    [switch]$NoBrowser
)

$ErrorActionPreference = 'Stop'

# Every domain module's feature, the same list as `just serve-all`.
$features = 'rates,wms,inv,oms,pos,tms,ar,ap,proc,mes,qms,cmms,crm,subs,fa,psa,fsm,con,re,rent,brew,scrap,aqua,marina,nurs'
$serverUrl = 'http://127.0.0.1:3000'
$appUrl = 'http://127.0.0.1:8080/'

function Write-Step([string]$text) { Write-Host "==> $text" -ForegroundColor Cyan }

function Test-PortInUse([int]$port) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $client.Connect('127.0.0.1', $port)
        return $true
    } catch {
        return $false
    } finally {
        $client.Dispose()
    }
}

function Wait-Until([scriptblock]$check, [int]$seconds, [string]$what) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            if (& $check) { return }
        } catch {
            # Not up yet; keep waiting.
        }
        Start-Sleep -Milliseconds 500
    }
    throw "Timed out waiting for $what."
}

function ConvertTo-Base64Url([byte[]]$bytes) {
    [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

$appDir = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not (Test-Path (Join-Path $ServerPath 'Cargo.toml'))) {
    throw "No tpt-erp-rust checkout at '$ServerPath'. Clone it next to this repository, or pass -ServerPath."
}
$serverDir = (Resolve-Path $ServerPath).Path

foreach ($port in 3000, 8080) {
    if (Test-PortInUse $port) {
        throw "Port $port is already in use. Stop the program using it, then start again."
    }
}

$logs = Join-Path $appDir 'logs'
New-Item -ItemType Directory -Force -Path $logs | Out-Null

$children = @()
try {
    # 1. The server: build it, then run it with a fresh secret.
    Write-Step 'Building erp-server (the first build can take a few minutes)'
    Push-Location $serverDir
    try {
        # cargo writes progress to stderr; under 'Stop' PowerShell would treat that as a failure, so relax it here.
        $previous = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            & cargo build -p erp-server 2>&1 | Out-File (Join-Path $logs 'server-build.log') -Encoding utf8
        } finally {
            $ErrorActionPreference = $previous
        }
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed. See logs\server-build.log." }
    } finally {
        Pop-Location
    }

    $bytes = New-Object byte[] 32
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $secret = -join ($bytes | ForEach-Object { $_.ToString('x2') })

    Write-Step 'Starting erp-server on 127.0.0.1:3000'
    $env:TPT_JWT_SECRET = $secret
    $env:TPT_BIND = '127.0.0.1:3000'
    try {
        $server = Start-Process -FilePath (Join-Path $serverDir 'target\debug\erp-server.exe') `
            -WorkingDirectory $serverDir -PassThru -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $logs 'server.log') `
            -RedirectStandardError (Join-Path $logs 'server-error.log')
    } finally {
        Remove-Item Env:\TPT_JWT_SECRET, Env:\TPT_BIND -ErrorAction SilentlyContinue
    }
    $children += $server
    Wait-Until { (Invoke-WebRequest -UseBasicParsing "$serverUrl/health" -TimeoutSec 2).StatusCode -eq 200 } 60 'erp-server to answer /health'

    # 2. The app: trunk dev server with the every-module config and the /api proxy.
    $trunk = (Get-Command trunk -ErrorAction SilentlyContinue).Source
    if (-not $trunk) { $trunk = Join-Path $env:USERPROFILE '.cargo\bin\trunk.exe' }
    if (-not (Test-Path $trunk)) { throw 'trunk is not installed. Run: cargo install trunk' }

    Write-Step 'Starting the app dev server on http://127.0.0.1:8080 (the first build can take a few minutes)'
    $env:TPT_APP_ERP_CONFIG = 'tpt-app-erp.dev.toml'
    try {
        $app = Start-Process -FilePath $trunk -ArgumentList @('serve', '--features', $features) `
            -WorkingDirectory $appDir -PassThru -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $logs 'app.log') `
            -RedirectStandardError (Join-Path $logs 'app-error.log')
    } finally {
        Remove-Item Env:\TPT_APP_ERP_CONFIG -ErrorAction SilentlyContinue
    }
    $children += $app
    Wait-Until { (Invoke-WebRequest -UseBasicParsing $appUrl -TimeoutSec 2).StatusCode -eq 200 } 600 'the app to answer on port 8080'

    # 3. A development token, signed with this run's secret (HS256, as erp-server checks it).
    $header = ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))
    $roleList = (($Roles -split ',') | ForEach-Object { '"' + $_.Trim() + '"' }) -join ','
    $exp = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 8 * 3600
    $payload = ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes("{`"sub`":`"local`",`"tenant`":`"acme`",`"roles`":[$roleList],`"exp`":$exp}"))
    $hmac = [System.Security.Cryptography.HMACSHA256]::new([Text.Encoding]::UTF8.GetBytes($secret))
    $signature = ConvertTo-Base64Url ($hmac.ComputeHash([Text.Encoding]::UTF8.GetBytes("$header.$payload")))
    $token = "$header.$payload.$signature"

    # Check the token against the running server through the proxy before handing it out.
    $check = Invoke-WebRequest -UseBasicParsing -Headers @{ Authorization = "Bearer $token" } -Uri "${appUrl}api/gl/accounts" -TimeoutSec 10
    if ($check.StatusCode -ne 200) { throw "The token was refused by the server (HTTP $($check.StatusCode))." }

    try {
        Set-Clipboard -Value $token
        $copied = 'copied to the clipboard'
    } catch {
        $copied = 'could not be copied; copy it from below'
    }

    Write-Host ''
    Write-Host 'TPT ERP is running.' -ForegroundColor Green
    Write-Host "  App:     $appUrl"
    Write-Host "  Server:  $serverUrl"
    Write-Host "  Logs:    $logs"
    Write-Host "  Roles:   $Roles"
    Write-Host "  Sign in: paste the token (it is $copied):"
    Write-Host ''
    Write-Host $token
    Write-Host ''
    Write-Host 'Press Ctrl+C here to stop both servers.'

    if (-not $NoBrowser) { Start-Process $appUrl }

    # Keep running until one of the servers stops or the window is closed.
    while (-not $server.HasExited -and -not $app.HasExited) {
        Start-Sleep -Seconds 2
    }
    Write-Host 'A server stopped. See the logs.' -ForegroundColor Yellow
} finally {
    foreach ($child in $children) {
        if ($child -and -not $child.HasExited) {
            Stop-Process -Id $child.Id -Force -ErrorAction SilentlyContinue
        }
    }
    Write-Step 'Stopped.'
}
