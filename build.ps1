# Build SketchCraft 3D (application + installer) with Cargo.
# Works with the MSVC toolchain when Visual Studio Build Tools are installed;
# on machines with only the GNU toolchain, MinGW linker tools are added to PATH.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root
if ((Test-Path "C:\rsbuild\mingw64\bin") -and -not (Get-Command cl.exe -ErrorAction SilentlyContinue)) {
    $env:PATH = "C:\rsbuild\mingw64\bin;$env:PATH"
}
$offline = @()
if ($env:SC3D_ONLINE -ne "1") { $offline = @("--offline") }

cargo build @offline --release -p ca-app
if ($LASTEXITCODE -ne 0) { throw "Application build failed" }
New-Item -ItemType Directory -Force -Path dist | Out-Null
Copy-Item target\release\SketchCraft3D.exe dist\SketchCraft3D.exe -Force

cargo build @offline --release -p ca-setup
if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }
Copy-Item target\release\SketchCraft3D_Setup_x64.exe dist\SketchCraft3D_Setup_x64.exe -Force

Write-Host "Built:"
Get-ChildItem dist | Select-Object Name, Length
