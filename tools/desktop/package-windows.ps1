param(
    [Parameter(Mandatory)][string]$BuildDir,
    [Parameter(Mandatory)][string]$RustExe,
    [Parameter(Mandatory)][string]$RuntimeBin,
    [Parameter(Mandatory)][string]$OutputDir,
    [string]$InnoCompiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Source = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Build = (Resolve-Path $BuildDir).Path
$Editor = (Resolve-Path $RustExe).Path
$Runtime = (Resolve-Path $RuntimeBin).Path
$Abi = (Resolve-Path (Join-Path $Build 'tools\cross\velnosub-abi.dll')).Path
$Output = (New-Item -ItemType Directory -Path $OutputDir -Force).FullName
$Payload = Join-Path ([System.IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$Installer = Join-Path $PSScriptRoot 'velnosub.iss'
$Objdump = Join-Path $Runtime 'objdump.exe'
$Version = '0.1.1'
New-Item -ItemType Directory -Path $Payload | Out-Null

try {
    $Entry = Join-Path $Payload 'Velnosub.exe'
    Copy-Item -LiteralPath $Editor -Destination $Entry
    Copy-Item -LiteralPath $Abi -Destination $Payload
    Copy-Item -LiteralPath (Join-Path $Source 'automation') -Destination $Payload -Recurse
    Copy-Item -LiteralPath (Join-Path $Source 'src\libresrc\default_config.json') -Destination $Payload
    Copy-Item -LiteralPath (Join-Path $Source 'tools\cross\apk-ui\seed\DejaVuSans.ttf') -Destination $Payload
    Copy-Item -LiteralPath (Join-Path $Source 'LICENCE') -Destination $Payload
    $Notices = Join-Path (Split-Path -Parent $Runtime) 'share\licenses'
    if (Test-Path -LiteralPath $Notices) {
        Copy-Item -LiteralPath $Notices -Destination (Join-Path $Payload 'licenses') -Recurse
    }

    $Pending = [System.Collections.Generic.Queue[string]]::new()
    $Pending.Enqueue($Entry)
    $Pending.Enqueue((Join-Path $Payload 'velnosub-abi.dll'))
    $System32 = [Environment]::GetFolderPath('System')
    while ($Pending.Count) {
        $Binary = $Pending.Dequeue()
        $Imports = & $Objdump -p $Binary
        foreach ($Line in $Imports) {
            if ($Line -notmatch '^\s*DLL Name:\s*(.+\.dll)\s*$') { continue }
            $Name = $Matches[1]
            $Destination = Join-Path $Payload $Name
            if (Test-Path -LiteralPath $Destination) { continue }
            if ($Name -match '^(api-ms-win-|ext-ms-win-)' -or
                (Test-Path -LiteralPath (Join-Path $System32 $Name))) { continue }
            $Dependency = Join-Path $Runtime $Name
            if (!(Test-Path -LiteralPath $Dependency)) { throw "Missing dependency $Name for $Binary" }
            Copy-Item -LiteralPath $Dependency -Destination $Destination
            $Pending.Enqueue($Destination)
        }
    }

    & $InnoCompiler "/DPayload=$Payload" "/DOutput=$Output" "/DDesktopVersion=$Version" $Installer

    New-Item -ItemType File -Path (Join-Path $Payload 'portable.flag') | Out-Null
    & $InnoCompiler "/DPayload=$Payload" "/DOutput=$Output" "/DDesktopVersion=$Version" /DPortable $Installer
    Compress-Archive -Path (Join-Path $Payload '*') -DestinationPath (Join-Path $Output 'Velnosub-windows-x64-portable.zip') -Force
}
finally {
    Remove-Item -LiteralPath $Payload -Force -Recurse
}
