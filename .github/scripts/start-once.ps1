# Starts a finished LINGUA, waits for its window and closes it. Fails when one of these does not happen.
param([Parameter(Mandatory)][string]$Path)

$env:LINGUA_HOME = Join-Path $env:RUNNER_TEMP "lingua-$(Get-Random)"
$program = Start-Process $Path -PassThru
$program.Handle | Out-Null # Without it, PowerShell forgets the exit code.
for ($i = 0; $i -lt 60 -and !$program.HasExited -and !$program.MainWindowHandle; $i++) {
  Start-Sleep -Milliseconds 500
  $program.Refresh()
}
Start-Sleep 8
$log = Get-Content "$env:LINGUA_HOME\local\logs\lingua.log"
$log
if ($program.HasExited) { throw "LINGUA has ended by itself with the code $($program.ExitCode)." }
if ($program.MainWindowTitle -ne "LINGUA") { throw "There is no window, only '$($program.MainWindowTitle)'." }
if ($log -match " ERROR ") { throw "LINGUA has written an error into its log." }
$program.CloseMainWindow() | Out-Null
if (!$program.WaitForExit(20000)) { throw "LINGUA is still running after its window was closed." }
if ($program.ExitCode -ne 0) { throw "LINGUA has ended with the code $($program.ExitCode)." }
