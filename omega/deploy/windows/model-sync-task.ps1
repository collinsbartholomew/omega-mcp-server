# Register a scheduled task that refreshes the model allowlists every 30
# minutes on Windows. Run from an elevated PowerShell once:
#   powershell -ExecutionPolicy Bypass -File model-sync-task.ps1
#
# Credentials: set them once with `setx NVIDIA_AGENT_1 nvapi-...` etc. (or set
# OMEGA_KEYS_FILE to a KEY=VALUE file). Scheduled tasks inherit the user
# environment, so the daemon picks them up without extra configuration.
$action = New-ScheduledTaskAction -Execute "$env:LOCALAPPDATA\Programs\omega\omega-auto-services.exe" -Argument "once"
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 30)
Register-ScheduledTask -TaskName "OmegaModelSync" -Action $action -Trigger $trigger -Description "Refresh Omega model allowlists" -Force
