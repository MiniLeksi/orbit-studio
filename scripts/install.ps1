# Copies the built program to its permanent place, so new builds never touch the running copy.
$ErrorActionPreference = 'Stop'
$built = Join-Path (Split-Path $PSScriptRoot) 'target\release\orbit-studio.exe'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Orbit Studio'
$program = Join-Path $folder 'orbit-studio.exe'
if (-not (Test-Path $built)) { throw 'Build it first: cargo build --release' }
if (Get-Process orbit-studio -ErrorAction SilentlyContinue) {
    throw 'Orbit Studio is running. Choose Exit from the planet icon, then run this again.'
}
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $built $program -Force
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'Orbit Studio.lnk'
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($start)
$shortcut.TargetPath = $program
$shortcut.Save()
# Through Explorer, so closing this terminal does not end the program.
explorer.exe $program
"Installed in $folder and started. It is in the Start menu as Orbit Studio."
