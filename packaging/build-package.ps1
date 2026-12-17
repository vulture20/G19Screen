# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Copyright (C) 2026 G19Screen-Mitwirkende
#
# Baut aus target\release das signierte Treiberpaket und den Installer.
# Wird von der CI aufgerufen, nachdem `cargo build --workspace --release` lief.
#
# Signaturzertifikat:
#   Sind die Umgebungsvariablen SIGNING_CERT_PFX_BASE64 und SIGNING_CERT_PASSWORD
#   gesetzt (GitHub-Secrets), wird damit signiert. Sonst entsteht ein
#   kurzlebiges Testzertifikat „CN=G19Screen Test“; solche Builds sind nur zum
#   Ausprobieren gedacht, weil jedes ein anderes Zertifikat hat.
#
# Ergebnis:
#   package\   Inhalt des Installers (auch einzeln als ZIP)
#   dist\      G19Screen-Setup-<Version>.exe und G19Screen-<Version>-Paket.zip

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-Tool {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$([IO.Path]::GetFileName($Exe)) fehlgeschlagen (Code $LASTEXITCODE)" }
}

# --- Version -----------------------------------------------------------------
$version = ((cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages |
    Where-Object name -eq 'g19screen-setup').version
Write-Host "Version: $version"

# --- Windows Driver Kit ------------------------------------------------------
$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$wdk = Get-ChildItem $kits -Directory |
    Where-Object { $_.Name -like '10.*' -and (Test-Path "$($_.FullName)\x64\stampinf.exe") } |
    Sort-Object Name | Select-Object -Last 1
if (-not $wdk) { throw 'Windows Driver Kit nicht gefunden' }
$stampinf = "$($wdk.FullName)\x64\stampinf.exe"
$inf2cat = "$($wdk.FullName)\x86\Inf2Cat.exe"
$signtool = "$($wdk.FullName)\x64\signtool.exe"
Write-Host "WDK: $($wdk.FullName)"

# --- Paket zusammenstellen ---------------------------------------------------
$pkg = Join-Path $root 'package'
$dist = Join-Path $root 'dist'
Remove-Item -Recurse -Force $pkg, $dist -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$pkg\driver", "$pkg\winusb", $dist | Out-Null

Copy-Item target\release\G19ScreenDriver.dll, crates\g19screen-driver\G19ScreenDriver.inf "$pkg\driver\"
Copy-Item packaging\G19WinUSB.inf "$pkg\winusb\"
Copy-Item target\release\g19screen-setup.exe, target\release\g19screen-service.exe, target\release\g19screen-agent.exe, target\release\g19screen-settings.exe, target\release\g19ctl.exe $pkg
Copy-Item README.md, CHANGELOG.md, LICENSE, THIRD_PARTY_NOTICES.md, packaging\cleanup.ps1, assets\g19screen.ico $pkg

# Mitgelieferte Plugins: je plugins\<Ordner>\plugin.toml plus das dort unter
# „befehl“ genannte Programm aus target\release
$pluginExes = @()
foreach ($dir in Get-ChildItem plugins -Directory) {
    $manifest = Join-Path $dir.FullName 'plugin.toml'
    if (-not (Test-Path $manifest)) { continue }
    $id = (Select-String -Path $manifest -Pattern '^id\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    $exe = (Select-String -Path $manifest -Pattern '^befehl\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    $target = "$pkg\plugins\$id"
    New-Item -ItemType Directory -Force $target | Out-Null
    Copy-Item $manifest, "target\release\$exe" $target
    $pluginExes += "$target\$exe"
    Write-Host "Plugin $id ($exe)"
}

# UMDF-Version muss zu wdf-umdf-sys passen (UMDF_V in dessen build.rs)
Invoke-Tool $stampinf @('-f', "$pkg\driver\G19ScreenDriver.inf", '-a', 'amd64', '-u', '2.31.0', '-v', "$version.0", '-d', '*')
Invoke-Tool $stampinf @('-f', "$pkg\winusb\G19WinUSB.inf", '-a', 'amd64', '-v', "$version.0", '-d', '*')
Invoke-Tool $inf2cat @("/driver:$pkg\driver", '/os:10_X64', '/uselocaltime')
Invoke-Tool $inf2cat @("/driver:$pkg\winusb", '/os:10_X64', '/uselocaltime')

# --- Zertifikat --------------------------------------------------------------
if ($env:SIGNING_CERT_PFX_BASE64 -and $env:SIGNING_CERT_PASSWORD) {
    Write-Host 'Signiere mit dem dauerhaften Zertifikat aus den GitHub-Secrets.'
    $pfx = Join-Path ([IO.Path]::GetTempPath()) 'g19screen-signing.pfx'
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:SIGNING_CERT_PFX_BASE64))
    try {
        $pw = ConvertTo-SecureString $env:SIGNING_CERT_PASSWORD -AsPlainText -Force
        $cert = Import-PfxCertificate -FilePath $pfx -Password $pw -CertStoreLocation Cert:\CurrentUser\My
    } finally {
        Remove-Item $pfx -Force
    }
    "SIGNING_KIND=dauerhaft" >> $env:GITHUB_ENV
} else {
    Write-Warning 'Keine Signatur-Secrets gefunden, verwende ein kurzlebiges Testzertifikat.'
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=G19Screen Test' `
        -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(5)
    "SIGNING_KIND=test" >> $env:GITHUB_ENV
}

try {
    Export-Certificate -Cert $cert -FilePath "$pkg\G19Screen.cer" | Out-Null
    Write-Host "Zertifikat: $($cert.Subject), Fingerabdruck $($cert.Thumbprint)"

    function Invoke-Sign([string[]]$Files) {
        Invoke-Tool $signtool (@('sign', '/fd', 'SHA256', '/sha1', $cert.Thumbprint, '/s', 'My') + $Files)
    }

    Invoke-Sign @(
        "$pkg\driver\G19ScreenDriver.dll", "$pkg\driver\G19ScreenDriver.cat",
        "$pkg\winusb\G19WinUSB.cat",
        "$pkg\g19screen-setup.exe", "$pkg\g19screen-service.exe", "$pkg\g19screen-agent.exe",
        "$pkg\g19screen-settings.exe", "$pkg\g19ctl.exe"
    )
    if ($pluginExes) { Invoke-Sign $pluginExes }

    # --- Installer -----------------------------------------------------------
    $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    if (-not (Test-Path $iscc)) {
        Write-Host 'Inno Setup fehlt, installiere es …'
        Invoke-Tool choco @('install', 'innosetup', '-y', '--no-progress')
    }
    Invoke-Tool $iscc @("/DAppVersion=$version", "/DSourceDir=$pkg", "/O$dist", 'packaging\G19Screen.iss')
    $setup = "$dist\G19Screen-Setup-$version.exe"
    Invoke-Sign @($setup)
} finally {
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
}

Compress-Archive -Path "$pkg\*" -DestinationPath "$dist\G19Screen-$version-Paket.zip"
Get-ChildItem $dist | Format-Table Name, Length
