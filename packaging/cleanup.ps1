# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Copyright (C) 2026 G19Screen-Mitwirkende
#
# Wird vom Deinstallationsprogramm aufgerufen: entfernt Dienst, Anzeigegeraet,
# Treiberpakete und das G19Screen-Zertifikat.

$ErrorActionPreference = 'Continue'
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$logDir = Join-Path $env:ProgramData 'G19Screen'
New-Item -ItemType Directory -Force $logDir | Out-Null
Start-Transcript -Path (Join-Path $logDir 'uninstall.log') -Force | Out-Null

Stop-Process -Name g19screen-agent, g19screen-settings -Force -ErrorAction SilentlyContinue
Get-Process | Where-Object { $_.Path -like "$dir\plugins\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
& "$dir\g19screen-service.exe" uninstall-service
& "$dir\g19screen-setup.exe" uninstall

# Treiberpakete (Anzeigetreiber und WinUSB) aus dem Treiberspeicher entfernen
Get-WindowsDriver -Online |
    Where-Object { $_.OriginalFileName -match '(g19screendriver|g19winusb)\.inf$' } |
    ForEach-Object { pnputil.exe /delete-driver $_.Driver /uninstall /force }

# Zertifikat wieder austragen
foreach ($store in 'Root', 'TrustedPublisher') {
    Get-ChildItem "Cert:\LocalMachine\$store" |
        Where-Object { $_.Subject -like 'CN=G19Screen*' } |
        Remove-Item -Verbose
}

Stop-Transcript | Out-Null
