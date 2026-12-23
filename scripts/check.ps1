# Format, lint, test and build. Lint has its own target folder so it can run beside the others.
$root = Split-Path $PSScriptRoot
Push-Location $root
cargo fmt --check
$failed = @(if ($LASTEXITCODE) { 'format' })
$steps = [ordered]@{
    lint  = 'clippy --all-targets --target-dir target/lint -- -D warnings'
    test  = 'test'
    build = 'build --release'
}
$running = foreach ($name in $steps.Keys) {
    $log = Join-Path $env:TEMP "orbit-check-$name.log"
    $p = Start-Process cargo $steps[$name] -NoNewWindow -PassThru -RedirectStandardError $log -RedirectStandardOutput "$log.out"
    $null = $p.Handle # keeps ExitCode readable after the process ends
    [pscustomobject]@{ Name = $name; Process = $p; Log = $log }
}
foreach ($r in $running) {
    $r.Process.WaitForExit()
    if ($r.Process.ExitCode) { $failed += $r.Name; Get-Content $r.Log, "$($r.Log).out" }
}
Pop-Location
if ($failed) { "FAILED: $($failed -join ', ')"; exit 1 }
'All checks passed.'
