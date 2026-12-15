# Install a per-user login task. No elevation, password or network prerequisite.
[CmdletBinding()]
param([switch]$Remove,[switch]$Status)
$ErrorActionPreference='Stop'
$name='DSHRelay-Desktop'
$dir=Join-Path $env:LOCALAPPDATA 'DSHRelay'
$exe=Join-Path $dir 'relay-agent.exe'
if ($Status) {
    $task=Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
    if ($task) { $task | Select-Object TaskName,State } else { Write-Output 'Not registered' }
    return
}
if ($Remove) {
    if (!(Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue)) { return }
    Disable-ScheduledTask -TaskName $name | Out-Null
    Stop-ScheduledTask -TaskName $name
    Unregister-ScheduledTask -TaskName $name -Confirm:$false
    return
}
if (!(Test-Path -LiteralPath $exe)) { throw 'Install the desktop agent first' }
$user=[Security.Principal.WindowsIdentity]::GetCurrent().Name
$principal=New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$trigger=New-ScheduledTaskTrigger -AtLogOn -User $user
# A forcibly terminated process can be reported as a completed task by Windows.
# IgnoreNew makes this cheap while it is running, and the lock prevents races.
$check=New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 1)
$action=New-ScheduledTaskAction -Execute $exe -WorkingDirectory $dir
$settings=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 30 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $name -Principal $principal -Action $action -Trigger @($trigger,$check) -Settings $settings -Description 'Run DSH Relay for the signed-in desktop user' -Force | Select-Object TaskName,State
Start-ScheduledTask -TaskName $name
