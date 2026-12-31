[CmdletBinding(DefaultParameterSetName='Store')]
param(
    [Parameter(Mandatory,ParameterSetName='Preview')][switch]$Preview,
    [Parameter(Mandatory,ParameterSetName='Store')][string]$IdentityName,
    [Parameter(Mandatory,ParameterSetName='Store')][string]$Publisher,
    [Parameter(Mandatory,ParameterSetName='Store')][string]$PublisherDisplayName,
    [Parameter(Mandatory,ParameterSetName='Store')][string]$DisplayName,
    [ValidatePattern('^[1-9]\d*\.\d+\.\d+\.0$')][string]$Version='1.0.0.0',
    [string]$SdkBin
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot\..\..").Path
if (!$SdkBin) {
    $SdkBin=Get-ChildItem -Path "$root\target\store-tools\sdk\bin\*\x64\makeappx.exe",
        "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty DirectoryName
}
if (!$SdkBin) { throw 'Provide -SdkBin with the Windows SDK x64 tools directory.' }
Push-Location $root
try {
    cargo build --locked --release --bin taskbar_music
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $work=(New-Item -ItemType Directory -Path "target\store\$([guid]::NewGuid())").FullName
    $stage=(New-Item -ItemType Directory -Path "$work\package").FullName
    Copy-Item "$PSScriptRoot\Assets" $stage -Recurse
    Copy-Item 'target\release\taskbar_music.exe' $stage
    [xml]$xml=Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw
    $package=$xml.Package
    $package.Identity.Version=$Version
    $output="$work\Riff-LOCAL-PREVIEW.msix"
    if (!$Preview) {
        $package.Identity.Name=$IdentityName
        $package.Identity.Publisher=$Publisher
        $package.Properties.PublisherDisplayName=$PublisherDisplayName
        $package.Properties.DisplayName=$DisplayName
        $package.Applications.Application.VisualElements.DisplayName=$DisplayName
        $package.Applications.Application.Extensions.Extension.StartupTask.DisplayName=$DisplayName
        New-Item -ItemType Directory -Force 'dist\store' | Out-Null
        $output="$root\dist\store\Riff-$Version-x64.msix"
    }
    $xml.Save("$stage\AppxManifest.xml")
    & "$SdkBin\makepri.exe" createconfig /cf "$work\pri.xml" /dq en-US /o
    if ($LASTEXITCODE) { throw 'PRI configuration failed' }
    # Keep every icon scale in the main index for a single-package upload.
    [xml]$pri=Get-Content "$work\pri.xml" -Raw
    $null=$pri.resources.RemoveChild($pri.resources.packaging)
    $pri.Save("$work\pri.xml")
    & "$SdkBin\makepri.exe" new /pr $stage /cf "$work\pri.xml" /of "$stage\resources.pri" /o
    if ($LASTEXITCODE) { throw 'Resource indexing failed' }
    & "$SdkBin\makeappx.exe" pack /d $stage /p $output /o
    if ($LASTEXITCODE) { throw 'Packaging failed' }
    & "$SdkBin\makeappx.exe" unpack /p $output /d "$work\verified" /o
    if ($LASTEXITCODE) { throw 'Unpack failed' }
    if ((Get-FileHash "$work\verified\taskbar_music.exe").Hash -ne (Get-FileHash 'target\release\taskbar_music.exe').Hash) {
        throw 'Packaged executable differs from release build'
    }
    Write-Output $output
} finally {
    Pop-Location
}
