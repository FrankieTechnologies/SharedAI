<#
.SYNOPSIS
    Plantilla oficial de compilacion y empaquetado para Windows (HeroZaGa Studios):
    - Compila x64 (x86_64), x86 (i686) y arm64 (aarch64).
    - Genera los instaladores Inno Setup 7 (x64, x86, arm64 y Universal con auto-deteccion).
    - Genera un unico paquete Portable Universal (.zip) con UN SOLO .exe en la raiz
      (sin subcarpetas separadas por arquitectura): usa el binario `x86` (i686) porque
      se ejecuta directamente en Windows x86 (nativo), Windows x64 (WOW64) y Windows 11 ARM64.
      Si tu app requiere >4 GB de RAM, cambia `$UniversalPortableArch = "x64"` (corre en x64 + ARM64).
    - Genera SHA256SUMS.txt en `target\packages\`.
#>

param(
    [Parameter(Mandatory = $false)]
    [switch]$SkipBuild,

    [Parameter(Mandatory = $false)]
    [switch]$KeepOld,

    [Parameter(Mandatory = $false)]
    [switch]$HostOnly,

    [Parameter(Mandatory = $false)]
    [switch]$Strict
)

$ErrorActionPreference = "Stop"
$RootDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$CargoPath = Join-Path $RootDir "Cargo.toml"
$OutDir = Join-Path $RootDir "target\packages"
$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)

# --- Personaliza estos valores para tu proyecto ---
$ProjectSlug = "sharedxai"
$MainExeName = "sharedxai.exe"
$IssRelativePath = "packaging\windows\installer.iss"
$UseInno = $true
$BuildInstallerUniversal = $true
$BuildInstallerX64 = $true
$BuildInstallerX86 = $true
$BuildInstallerArm64 = $true

# Portable universal de 1 solo .exe en la raiz (sin carpetas x86/ ni arm64/ separadas):
#   "x86" -> abarca x86 + x64 (WOW64) + arm64 (emulacion Windows 11) con un unico .exe
#   "x64" -> 64-bit nativo (x64 + arm64 via Prism; no corre en Windows 32-bit)
$BuildPortableUniversal = $true
$UniversalPortableArch = "x86"

# Opcionales: portables individuales por arquitectura (desactivados por defecto)
$BuildPortableX64 = $false
$BuildPortableX86 = $false
$BuildPortableArm64 = $false

$cargoRaw = Get-Content -LiteralPath $CargoPath -Raw -Encoding UTF8
$Ver = ([regex]::Match($cargoRaw, '(?m)\[(?:workspace\.)?package\](?:(?!^\s*\[)[\s\S])*?^\s*version\s*=\s*"([^"]+)"')).Groups[1].Value.Trim()
if (-not $Ver) { throw "No se pudo leer la version desde $CargoPath" }
$NumVer = ($Ver -split '-')[0]

function Get-InnoCompiler {
    $candidates = @(
        (Join-Path $env:ProgramFiles "Inno Setup 7\ISCC.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 7\ISCC.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 7\ISCC.exe")
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath $c)) { return $c }
    }
    $cmd = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    throw "No se encontro Inno Setup 7 (ISCC.exe)."
}

$Iscc = if ($UseInno -and (Test-Path -LiteralPath (Join-Path $RootDir $IssRelativePath))) {
    Get-InnoCompiler
} else {
    $null
}

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
if (-not $KeepOld) {
    Get-ChildItem -Path $OutDir -File -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}

$tripleMap = @{
    "x64"   = "x86_64-pc-windows-msvc"
    "x86"   = "i686-pc-windows-msvc"
    "arm64" = "aarch64-pc-windows-msvc"
}
$NeededArches = @("x64", "x86", "arm64")
$Payloads = @{}
$IsCi = ($env:GITHUB_ACTIONS -eq "true")

Push-Location $RootDir
try {
    foreach ($a in $NeededArches) {
        $triple = $tripleMap[$a]
        $hostLine = (rustc -vV | Select-String '^host:').Line
        $useHostNative = ($a -eq "x64") -and (-not $env:VCINSTALLDIR) -and ($hostLine -match 'gnu')

        if ($HostOnly -and $a -ne "x64") {
            Write-Warning "[OMITIDO] $a ($triple) omitido por -HostOnly."
            continue
        }

        if ($useHostNative) {
            if (-not $SkipBuild) {
                cargo build --release
                if ($LASTEXITCODE -ne 0) { throw "Fallo cargo build --release (host)" }
            }
            $relDir = Join-Path $RootDir "target\release"
        } else {
            if (-not $SkipBuild) {
                cargo build --release --target $triple
                if ($LASTEXITCODE -ne 0) {
                    if ($Strict -or $IsCi -or $a -eq "x64") {
                        throw "Fallo cargo build --release --target $triple"
                    }
                    Write-Warning "[OMITIDO] No se pudo compilar $triple en este equipo."
                    continue
                }
            }
            $relDir = Join-Path $RootDir "target\$triple\release"
        }

        $mainExePath = Join-Path $relDir $MainExeName
        if (-not (Test-Path -LiteralPath $mainExePath)) {
            if ($Strict -or $IsCi) { throw "No existe binario para $a : $mainExePath" }
            Write-Warning "[OMITIDO] No se encontro $mainExePath; se omite $a."
            continue
        }
        $Payloads[$a] = @{ Dir = $relDir; Main = $mainExePath }
    }

    # --- 1. Instaladores Inno Setup 7 (x64, x86, arm64 y Universal) ---
    if ($UseInno -and $Iscc) {
        # Descargar/verificar WinFsp MSI para incluirlo en el instalador
        $winFspVersion = "2.2.26323"
        $winFspUrl = "https://github.com/winfsp/winfsp/releases/download/v2.2/winfsp-$winFspVersion.msi"
        $winFspSha256 = "36CE01F9EEDBBE6842B7FB4BEDC79D7D4F71983E8ACEB6877B46A07B331C7E19"
        $depsDir = Join-Path $RootDir "target\deps"
        New-Item -ItemType Directory -Path $depsDir -Force | Out-Null
        $winFspMsi = Join-Path $depsDir "winfsp-$winFspVersion.msi"
        if (-not (Test-Path -LiteralPath $winFspMsi)) {
            Write-Host "Descargando WinFsp $winFspVersion..."
            Invoke-WebRequest -Uri $winFspUrl -OutFile $winFspMsi -UseBasicParsing
        }
        $actualHash = (Get-FileHash -LiteralPath $winFspMsi -Algorithm SHA256).Hash.ToUpperInvariant()
        if ($actualHash -ne $winFspSha256) {
            Remove-Item -LiteralPath $winFspMsi -Force -ErrorAction SilentlyContinue
            throw "SHA256 invalido para WinFsp MSI (esperado $winFspSha256, obtenido $actualHash)"
        }

        $issPath = Join-Path $RootDir $IssRelativePath
        foreach ($pair in @(
            @{ Arch = "x64";   Enabled = $BuildInstallerX64 },
            @{ Arch = "x86";   Enabled = $BuildInstallerX86 },
            @{ Arch = "arm64"; Enabled = $BuildInstallerArm64 }
        )) {
            $a = $pair.Arch
            if ($pair.Enabled -and $Payloads.ContainsKey($a)) {
                & $Iscc "/Q" "/DAppVersion=$NumVer" "/DArch=$a" "/DUniversalMode=0" `
                    "/DPayloadExe=$($Payloads[$a].Main)" `
                    "/DWinFspMsi=$winFspMsi" `
                    "/DOutputDir=$OutDir" `
                    "/DOutputBaseFilename=$ProjectSlug-$Ver-windows-$a-setup" `
                    $issPath
                if ($LASTEXITCODE -ne 0) { throw "Fallo ISCC ($a)" }
            }
        }

        if ($BuildInstallerUniversal -and $Payloads.ContainsKey("x64") -and $Payloads.ContainsKey("x86") -and $Payloads.ContainsKey("arm64")) {
            & $Iscc "/Q" "/DAppVersion=$NumVer" "/DUniversalMode=1" `
                "/DPayloadExeX64=$($Payloads['x64'].Main)" `
                "/DPayloadExeX86=$($Payloads['x86'].Main)" `
                "/DPayloadExeArm64=$($Payloads['arm64'].Main)" `
                "/DWinFspMsi=$winFspMsi" `
                "/DOutputDir=$OutDir" `
                "/DOutputBaseFilename=$ProjectSlug-$Ver-windows-setup" `
                $issPath
            if ($LASTEXITCODE -ne 0) { throw "Fallo ISCC Universal" }
        }
    }

    # --- 2. Portable ZIP de ejecutable unico (sin subcarpetas por arquitectura) ---
    function New-SingleExePortableZip([string]$ZipName, [string]$SourceArch) {
        $stage = Join-Path ([System.IO.Path]::GetTempPath()) ("pkg_portable_" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $stage -Force | Out-Null
        try {
            Copy-Item -LiteralPath $Payloads[$SourceArch].Main -Destination (Join-Path $stage $MainExeName) -Force
            [System.IO.File]::WriteAllText((Join-Path $stage "portable.txt"), "portable=1`n", $Utf8NoBom)
            Compress-Archive -Path (Join-Path $stage "*") -DestinationPath (Join-Path $OutDir $ZipName) -CompressionLevel Optimal -Force
        } finally {
            Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    if ($BuildPortableUniversal) {
        $chosenArch = if ($Payloads.ContainsKey($UniversalPortableArch)) {
            $UniversalPortableArch
        } elseif ($Payloads.ContainsKey("x86")) {
            "x86"
        } elseif ($Payloads.ContainsKey("x64")) {
            "x64"
        } else {
            $null
        }
        if ($chosenArch) {
            New-SingleExePortableZip "$ProjectSlug-$Ver-windows-portable.zip" $chosenArch
        }
    }
    if ($BuildPortableX64 -and $Payloads.ContainsKey("x64")) {
        New-SingleExePortableZip "$ProjectSlug-$Ver-windows-x64-portable.zip" "x64"
    }
    if ($BuildPortableX86 -and $Payloads.ContainsKey("x86")) {
        New-SingleExePortableZip "$ProjectSlug-$Ver-windows-x86-portable.zip" "x86"
    }
    if ($BuildPortableArm64 -and $Payloads.ContainsKey("arm64")) {
        New-SingleExePortableZip "$ProjectSlug-$Ver-windows-arm64-portable.zip" "arm64"
    }

    # --- 3. Checksums ---
    $sumFile = Join-Path $OutDir "SHA256SUMS-windows.txt"
    $lines = Get-ChildItem -Path $OutDir -File | Where-Object { $_.Name -notlike "SHA256SUMS*" } | Sort-Object Name | ForEach-Object {
        "$((Get-FileHash -Path $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    }
    [System.IO.File]::WriteAllLines($sumFile, $lines, $Utf8NoBom)

    Write-Host "`nArtefactos Windows generados en ${OutDir}:" -ForegroundColor Green
    Get-ChildItem -LiteralPath $OutDir -File | Select-Object Name, Length | Format-Table -AutoSize
} finally {
    Pop-Location
}
