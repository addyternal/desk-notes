# Builds the package for the Microsoft Store: src-tauri/target/msix/Desk-Notes-<version>.msix
# It is not signed. The Store signs it after certification.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = "$root\src-tauri\target\msix"
$files = "$out\files"

$version = (Get-Content "$root\package.json" -Raw | ConvertFrom-Json).version
$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $makeappx) { throw 'makeappx.exe was not found. Install the Windows SDK.' }

Push-Location $root
try {
    npx tauri build --no-bundle
    if ($LASTEXITCODE) { throw 'The app could not be built' }
} finally { Pop-Location }

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory "$files\Assets" | Out-Null
Copy-Item "$root\src-tauri\target\release\desk-notes.exe" $files
foreach ($logo in 'StoreLogo', 'Square44x44Logo', 'Square150x150Logo') {
    Copy-Item "$root\src-tauri\icons\$logo.png" "$files\Assets"
}
# The Store keeps the fourth part of the version for itself.
$manifest = (Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw).Replace('Version="0.0.0.0"', "Version=`"$version.0`"")
[IO.File]::WriteAllText("$files\AppxManifest.xml", $manifest)

& $makeappx.FullName pack /o /d $files /p "$out\Desk-Notes-$version.msix"
if ($LASTEXITCODE) { throw 'The package could not be made' }
