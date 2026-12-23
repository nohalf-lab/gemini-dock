# gemini-dock Windows Installer (no admin required)
# Usage:
#   irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
# On older Windows 10 (PowerShell 5.1) if TLS 1.2 is not enabled by default:
#   [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
# If running a downloaded local copy:
#   powershell -ExecutionPolicy Bypass -File .\install.ps1
# Optional version pin:
#   $env:GEMINI_DOCK_VERSION = "v0.1.0"; irm https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.ps1 | iex
# Optional skip Desktop shortcut:
#   $env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT = "1"
# Optional allow unverified install if SHA256SUMS.txt is unavailable (not recommended):
#   $env:GEMINI_DOCK_ALLOW_UNVERIFIED = "1"

$ErrorActionPreference = "Stop"

function Install-GeminiDock {
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "Prebuilt Windows binaries for gemini-dock require 64-bit Windows (x86_64). On 32-bit Windows, please build from source with Cargo."
    }

    $repo = "nohalf-lab/gemini-dock"
    $assetName = "gemini-dock-windows-x86_64.exe"
    $version = if ($env:GEMINI_DOCK_VERSION) { $env:GEMINI_DOCK_VERSION.Trim() } else { "latest" }

    # Ensure TLS 1.2 on Windows PowerShell 5.1 before making any HTTPS requests
    try {
        [Net.ServicePointManager]::SecurityProtocol = `
            [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    } catch {
        # Ignore on newer .NET runtimes where TLS is managed by the OS
    }

    $installDir = Join-Path $env:LOCALAPPDATA "gemini-dock"
    $targetExe = Join-Path $installDir "gemini-dock.exe"

    # Fail fast BEFORE downloading if target binary is currently running or locked
    if (Test-Path -LiteralPath $targetExe) {
        try {
            $lockStream = [System.IO.File]::Open(
                $targetExe,
                [System.IO.FileMode]::Open,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::None
            )
            $lockStream.Close()
        } catch {
            Write-Host ""
            Write-Host "gemini-dock is currently running (or $targetExe is locked) and cannot be replaced while open." -ForegroundColor Yellow
            Write-Host "Please close gemini-dock first, then re-run this installer to finish installing." -ForegroundColor Cyan
            throw "Cannot overwrite $targetExe while it is in use. Close gemini-dock and try again."
        }
    }

    # Resolve /releases/latest redirect tag ONCE so binary + SHA256SUMS.txt always come from the same release
    if ($version -eq "latest") {
        $resolvedTag = $null
        try {
            $req = [System.Net.HttpWebRequest]::Create("https://github.com/$repo/releases/latest")
            $req.AllowAutoRedirect = $false
            $req.UserAgent = "gemini-dock-installer"
            $resp = $req.GetResponse()
            try {
                $location = $resp.Headers["Location"]
                if ($location -and $location -match '/releases/tag/([^/?#]+)$') {
                    $resolvedTag = $Matches[1]
                }
            } finally {
                $resp.Close()
            }
        } catch [System.Net.WebException] {
            if ($_.Exception.Response) {
                try {
                    $location = $_.Exception.Response.Headers["Location"]
                    if ($location -and $location -match '/releases/tag/([^/?#]+)$') {
                        $resolvedTag = $Matches[1]
                    }
                } finally {
                    $_.Exception.Response.Close()
                }
            }
        } catch {
            # Fall back to /releases/latest/download below
        }

        if ($resolvedTag) {
            $version = $resolvedTag
            $baseUrl = "https://github.com/$repo/releases/download/$resolvedTag"
        } else {
            $baseUrl = "https://github.com/$repo/releases/latest/download"
        }
    } else {
        $baseUrl = "https://github.com/$repo/releases/download/$version"
    }

    $binUrl = "$baseUrl/$assetName"
    $sumsUrl = "$baseUrl/SHA256SUMS.txt"

    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    # Unique per-process temp names so concurrent installer runs never collide on a fixed path.
    $stageExe = Join-Path $installDir "gemini-dock.exe.tmp.$PID"
    $stageSums = Join-Path $installDir "SHA256SUMS.txt.tmp.$PID"

    $prevProgressPreference = $ProgressPreference
    $ProgressPreference = "SilentlyContinue"

    try {
        Write-Host "Downloading $assetName ($version)..." -ForegroundColor Cyan
        try {
            Invoke-WebRequest -Uri $binUrl -OutFile $stageExe -UseBasicParsing
        } catch {
            Write-Host ""
            Write-Host "Could not download $assetName from $binUrl." -ForegroundColor Yellow
            Write-Host "The GitHub Release may not be published yet (the v0.1.0 release is currently a draft), so no release asset exists." -ForegroundColor Yellow
            Write-Host "Alternatives:" -ForegroundColor Cyan
            Write-Host "  1) Build from source (Rust stable): git clone https://github.com/$repo.git; cd gemini-dock; cargo build --release --bin gemini-dock"
            Write-Host "  2) Download the Windows CI artifact: GitHub -> Actions -> CI -> gemini-dock-windows-x86_64"
            throw
        }

        # Verify SHA256 checksum (fail closed unless GEMINI_DOCK_ALLOW_UNVERIFIED=1)
        $allowUnverified = ($env:GEMINI_DOCK_ALLOW_UNVERIFIED -eq "1")
        $sumsAvailable = $false
        try {
            Invoke-WebRequest -Uri $sumsUrl -OutFile $stageSums -UseBasicParsing
            $sumsAvailable = $true
        } catch {
            if ($allowUnverified) {
                Write-Host "Warning: SHA256SUMS.txt could not be downloaded; continuing unverified because GEMINI_DOCK_ALLOW_UNVERIFIED=1 is set." -ForegroundColor Yellow
            } else {
                throw "Failed to download SHA256SUMS.txt from $sumsUrl. Refusing to install an unverified binary (set `$env:GEMINI_DOCK_ALLOW_UNVERIFIED='1' to override)."
            }
        }

        if ($sumsAvailable) {
            $expectedHash = $null
            foreach ($line in (Get-Content -LiteralPath $stageSums)) {
                if ($line -match '^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$') {
                    $fileInSums = $Matches[2].Trim()
                    if ($fileInSums -eq $assetName -or $fileInSums.EndsWith("/$assetName")) {
                        $expectedHash = $Matches[1].ToLowerInvariant()
                        break
                    }
                }
            }

            if ($expectedHash) {
                $actualHash = (Get-FileHash -LiteralPath $stageExe -Algorithm SHA256).Hash.ToLowerInvariant()
                if ($actualHash -ne $expectedHash) {
                    throw "SHA256 checksum mismatch for $assetName! Expected $expectedHash, got $actualHash."
                }
                Write-Host "SHA256 verified: $actualHash" -ForegroundColor Green
            } elseif ($allowUnverified) {
                Write-Host "Warning: No entry for $assetName in SHA256SUMS.txt; continuing unverified because GEMINI_DOCK_ALLOW_UNVERIFIED=1 is set." -ForegroundColor Yellow
            } else {
                throw "No checksum entry for $assetName found in SHA256SUMS.txt. Refusing to install an unverified binary (set `$env:GEMINI_DOCK_ALLOW_UNVERIFIED='1' to override)."
            }
        }

        # Move staged file into place on the same volume with a brief retry loop (handles brief Defender scans)
        $moved = $false
        $lastMoveErr = $null
        for ($attempt = 1; $attempt -le 5; $attempt++) {
            try {
                Move-Item -LiteralPath $stageExe -Destination $targetExe -Force
                $moved = $true
                break
            } catch {
                $lastMoveErr = $_
                if ($attempt -lt 5) {
                    Start-Sleep -Milliseconds 400
                }
            }
        }
        if (-not $moved) {
            throw "Failed to move staged binary into $targetExe (close gemini-dock or retry after antivirus scan): $($lastMoveErr.Exception.Message)"
        }

        # Ensure %LOCALAPPDATA%\gemini-dock is in the User PATH while preserving REG_EXPAND_SZ
        $normalizedInstall = $installDir.TrimEnd('\').ToLowerInvariant()
        $envKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
        if ($null -eq $envKey) {
            $envKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Environment")
        }
        try {
            $rawUserPath = $envKey.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if ($null -eq $rawUserPath) {
                $rawUserPath = ""
            }
            $entries = @()
            if ($rawUserPath) {
                $entries = @($rawUserPath -split ';' | Where-Object { $_.Trim() -ne "" })
            }
            $alreadyInPath = $false
            foreach ($entry in $entries) {
                $expandedEntry = [Environment]::ExpandEnvironmentVariables($entry.Trim()).TrimEnd('\').ToLowerInvariant()
                if ($expandedEntry -eq $normalizedInstall) {
                    $alreadyInPath = $true
                    break
                }
            }

            if (-not $alreadyInPath) {
                $newUserPath = if ($entries.Count -gt 0) {
                    ($entries -join ';') + ';' + $installDir
                } else {
                    $installDir
                }
                $envKey.SetValue("Path", $newUserPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
                Write-Host "Added $installDir to your User PATH." -ForegroundColor Green

                # Broadcast WM_SETTINGCHANGE so Explorer and new terminals see the updated PATH
                try {
                    if (-not ("GeminiDockWin32.NativeMethods" -as [type])) {
                        Add-Type -Namespace "GeminiDockWin32" -Name "NativeMethods" -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Auto)]
public static extern System.IntPtr SendMessageTimeout(
    System.IntPtr hWnd,
    uint Msg,
    System.UIntPtr wParam,
    string lParam,
    uint fuFlags,
    uint uTimeout,
    out System.UIntPtr lpdwResult
);
"@ | Out-Null
                    }
                    $broadcastResult = [System.UIntPtr]::Zero
                    [void][GeminiDockWin32.NativeMethods]::SendMessageTimeout(
                        [System.IntPtr]0xffff,
                        0x001A,
                        [System.UIntPtr]::Zero,
                        "Environment",
                        0x0002,
                        5000,
                        [ref]$broadcastResult
                    )
                } catch {
                    # Best-effort notification
                }
            }
        } finally {
            $envKey.Dispose()
        }

        # Make available in the current PowerShell session right away
        if (-not (($env:Path -split ';') | Where-Object { $_.Trim().TrimEnd('\').ToLowerInvariant() -eq $normalizedInstall })) {
            $env:Path = "$installDir;$env:Path"
        }

        # Create Start Menu & Desktop launcher shortcuts independently (best-effort)
        $shortcutDesc = "gemini-dock $([char]0x2014) Lightweight pure-Rust AI sidebar"
        $startMenuShortcut = $null
        $desktopShortcut = $null
        $wshShell = $null
        try {
            $wshShell = New-Object -ComObject WScript.Shell
        } catch {
            Write-Host "Note: Could not initialize Windows shortcut helper ($($_.Exception.Message))." -ForegroundColor Yellow
        }

        if ($null -ne $wshShell) {
            try {
                $startMenuDir = [Environment]::GetFolderPath("Programs")
                if (-not [string]::IsNullOrWhiteSpace($startMenuDir)) {
                    New-Item -ItemType Directory -Path $startMenuDir -Force | Out-Null
                    $startMenuPath = Join-Path $startMenuDir "gemini-dock.lnk"
                    $shortcut = $wshShell.CreateShortcut($startMenuPath)
                    $shortcut.TargetPath = $targetExe
                    $shortcut.WorkingDirectory = $installDir
                    $shortcut.IconLocation = "$targetExe,0"
                    $shortcut.Description = $shortcutDesc
                    $shortcut.Save()
                    $startMenuShortcut = $startMenuPath
                }
            } catch {
                Write-Host "Note: Could not create Start Menu shortcut ($($_.Exception.Message))." -ForegroundColor Yellow
            }

            if ($env:GEMINI_DOCK_NO_DESKTOP_SHORTCUT -ne "1") {
                try {
                    $desktopDir = [Environment]::GetFolderPath("Desktop")
                    if (-not [string]::IsNullOrWhiteSpace($desktopDir) -and (Test-Path -LiteralPath $desktopDir)) {
                        $desktopPath = Join-Path $desktopDir "gemini-dock.lnk"
                        $shortcut = $wshShell.CreateShortcut($desktopPath)
                        $shortcut.TargetPath = $targetExe
                        $shortcut.WorkingDirectory = $installDir
                        $shortcut.IconLocation = "$targetExe,0"
                        $shortcut.Description = $shortcutDesc
                        $shortcut.Save()
                        $desktopShortcut = $desktopPath
                    }
                } catch {
                    Write-Host "Note: Could not create Desktop shortcut ($($_.Exception.Message))." -ForegroundColor Yellow
                }
            }
        }

        Write-Host ""
        Write-Host "Installed gemini-dock to $targetExe" -ForegroundColor Green
        if ($startMenuShortcut) {
            Write-Host "Start Menu shortcut: $startMenuShortcut" -ForegroundColor Green
        }
        if ($desktopShortcut) {
            Write-Host "Desktop shortcut:    $desktopShortcut" -ForegroundColor Green
        }
        Write-Host ""
        Write-Host "Quick start: launch 'gemini-dock' (Start Menu/Desktop or 'gemini-dock') -> works immediately with Gemini Web (no API key or Node.js required; Alt+Shift+Space anytime)." -ForegroundColor Cyan
        Write-Host "Power users: switch to Direct Mode anytime for GEMINI_API_KEY (https://aistudio.google.com/apikey), Ollama/LM Studio, or Antigravity (agy)." -ForegroundColor Cyan
    } finally {
        $ProgressPreference = $prevProgressPreference
        if (Test-Path -LiteralPath $stageExe) {
            Remove-Item -LiteralPath $stageExe -Force -ErrorAction SilentlyContinue
        }
        if (Test-Path -LiteralPath $stageSums) {
            Remove-Item -LiteralPath $stageSums -Force -ErrorAction SilentlyContinue
        }
    }
}

Install-GeminiDock
