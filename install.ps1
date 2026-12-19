# visorPdf installer for Windows 10/11 (64-bit). No administrator rights needed.
#   irm https://raw.githubusercontent.com/yagoEstudios/visorPdf/main/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if ([Environment]::OSVersion.Version.Major -lt 10 -or -not [Environment]::Is64BitOperatingSystem) {
        throw 'visorPdf needs 64-bit Windows 10 or 11.'
    }

    $release = Invoke-RestMethod 'https://api.github.com/repos/yagoEstudios/visorPdf/releases/latest' -Headers @{ 'User-Agent' = 'visorPdf-install' }
    $asset = $release.assets | Where-Object { $_.name -eq 'visorPdf-setup.exe' } | Select-Object -First 1
    if (-not $asset -or $asset.digest -notlike 'sha256:*') { throw 'The latest release has no valid installer.' }

    $file = Join-Path ([IO.Path]::GetTempPath()) ("visorPdf-setup-{0}.exe" -f [Guid]::NewGuid().ToString('N'))
    try {
        Write-Host "Downloading visorPdf $($release.tag_name)..."
        Invoke-WebRequest $asset.browser_download_url -OutFile $file -UseBasicParsing

        # The file must match the checksum published by GitHub.
        $hash = (Get-FileHash $file -Algorithm SHA256).Hash
        if ($hash -ne $asset.digest.Substring(7)) { throw 'The download is damaged. Nothing was installed.' }

        Write-Host 'Installing...'
        $setup = Start-Process $file -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
        if ($setup.ExitCode -ne 0) { throw "The installer failed (code $($setup.ExitCode))." }
    }
    finally {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue }
    }
    Write-Host 'Done. visorPdf is in the Start menu.'

    # Windows only lets the user change the default app, so this opens the right settings page.
    $answer = ''
    try { $answer = Read-Host 'Make visorPdf the default PDF viewer? (y/n)' } catch { }
    if ($answer -match '^\s*y(es)?\s*$') {
        if ([Environment]::OSVersion.Version.Build -ge 22000) {
            Write-Host 'In the window that opens, click "Set default", or choose visorPdf for .pdf.'
            Start-Process 'ms-settings:defaultapps?registeredAppUser=visorPdf'
        }
        else {
            Write-Host 'In the window that opens: "Set defaults by app" > visorPdf > Manage > .pdf'
            Start-Process 'ms-settings:defaultapps'
        }
    }
    else {
        Write-Host 'You can do it later in Settings > Apps > Default apps.'
    }
}
