@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0Uninstall-OpenApps.ps1" %*
pause
