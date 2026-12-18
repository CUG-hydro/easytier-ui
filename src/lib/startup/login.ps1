$ErrorActionPreference = 'Stop'
$user = [Security.Principal.WindowsIdentity]::GetCurrent()
$name = 'EasyTier-UI-' + $user.User.Value
switch ($env:ET_ACTION) {
    'query' {
        if (!(Get-ScheduledTask -TaskName $name -TaskPath '\' -ErrorAction SilentlyContinue)) { exit 2 }
    }
    'disable' {
        Unregister-ScheduledTask -TaskName $name -TaskPath '\' -Confirm:$false
    }
    'enable' {
        $argsLine = '--auto-connect "' + $env:ET_PROFILE + '"'
        $action = New-ScheduledTaskAction -Execute $env:ET_EXE -Argument $argsLine
        $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user.Name
        $principal = New-ScheduledTaskPrincipal -UserId $user.Name -LogonType Interactive -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
        Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
    }
}
