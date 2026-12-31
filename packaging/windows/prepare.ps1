param(
    [Parameter(Mandatory)][string]$Executable,
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'

# Both the UI and --background run from this executable. Pin the process
# handle before checking its path and SID so PID reuse cannot redirect Kill().
$currentSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
foreach ($process in Get-Process -Name ritmera -ErrorAction SilentlyContinue) {
    try {
        try {
            $null = $process.Handle
            if (![string]::Equals($process.Path, $Executable, [StringComparison]::OrdinalIgnoreCase)) { continue }
        } catch {
            # Inaccessible processes (e.g. another account) are never targets.
            continue
        }
        $instance = Get-CimInstance Win32_Process -Filter "ProcessId = $($process.Id)"
        if (!$instance -or $process.HasExited) { continue }
        try {
            $owner = Invoke-CimMethod -InputObject $instance -MethodName GetOwnerSid
            if ($owner.ReturnValue -ne 0 -or $owner.Sid -ne $currentSid) { continue }

            # Leave open editors alone. The user must close the window first.
            if ($instance.CommandLine -notmatch '\s--background(\s|$)') {
                throw 'Close Ritmera and retry.'
            }
            if (!$process.HasExited) { $process.Kill() }
            if (!$process.WaitForExit(5000)) { throw 'Ritmera is still running.' }
        } catch {
            if (!$process.HasExited) { throw }
        }
    } finally {
        $process.Dispose()
    }
}

if ($Uninstall) {
    $run = Get-ItemPropertyValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Ritmera -ErrorAction SilentlyContinue
    if ($run -and $run -ne ('"' + $Executable + '" --login')) { return }
    # History may be unavailable on Windows Server without a desktop session.
    try {
        [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]::History.Clear('dev.maltronic.ritmera')
    } catch {
        Write-Warning 'Windows notification history is unavailable.'
    }
}
