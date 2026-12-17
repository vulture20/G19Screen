# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Copyright (C) 2026 G19Screen-Mitwirkende
#
# Erzeugt das dauerhafte, selbstsignierte Signaturzertifikat fuer G19Screen.
# Einmalig auf deinem eigenen Rechner ausfuehren (normale PowerShell genuegt):
#
#   powershell -ExecutionPolicy Bypass -File .\New-SigningCert.ps1
#
# Ergebnis im aktuellen Ordner:
#   G19Screen-Signing.pfx       privater Schluessel, sicher aufbewahren!
#   G19Screen-Signing.pfx.txt   derselbe Inhalt als Base64 fuer das GitHub-Secret
#   G19Screen.cer               oeffentliches Zertifikat (ungefaehrlich)
#
# Danach im Repository unter Settings > Secrets and variables > Actions
# zwei Secrets anlegen:
#   SIGNING_CERT_PFX_BASE64   = Inhalt von G19Screen-Signing.pfx.txt
#   SIGNING_CERT_PASSWORD     = das hier eingegebene Passwort
# Anschliessend G19Screen-Signing.pfx.txt loeschen.

$ErrorActionPreference = 'Stop'

$password = Read-Host -AsSecureString 'Passwort fuer die PFX-Datei'
$confirm  = Read-Host -AsSecureString 'Passwort wiederholen'
$plain1 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($password))
$plain2 = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($confirm))
if ($plain1 -ne $plain2) { throw 'Die Passwoerter stimmen nicht ueberein.' }
if ($plain1.Length -lt 12) { throw 'Bitte mindestens 12 Zeichen verwenden.' }

$cert = New-SelfSignedCertificate `
    -Type CodeSigningCert `
    -Subject 'CN=G19Screen' `
    -FriendlyName 'G19Screen Treibersignatur' `
    -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
    -KeyExportPolicy Exportable `
    -CertStoreLocation Cert:\CurrentUser\My `
    -NotAfter (Get-Date).AddYears(15)

try {
    Export-PfxCertificate -Cert $cert -FilePath 'G19Screen-Signing.pfx' -Password $password | Out-Null
    Export-Certificate -Cert $cert -FilePath 'G19Screen.cer' | Out-Null
    [Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path 'G19Screen-Signing.pfx'))) |
        Set-Content -NoNewline -Encoding ascii 'G19Screen-Signing.pfx.txt'
} finally {
    # Der private Schluessel soll nur in der PFX-Datei liegen, nicht im Zertifikatsspeicher.
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)"
}

Write-Host ''
Write-Host "Fertig. Fingerabdruck: $($cert.Thumbprint)"
Write-Host 'Jetzt die zwei GitHub-Secrets anlegen (siehe Kopf dieses Skripts),'
Write-Host 'danach G19Screen-Signing.pfx.txt loeschen und G19Screen-Signing.pfx'
Write-Host 'zusammen mit dem Passwort sicher aufbewahren (z. B. im Passwortmanager).'
