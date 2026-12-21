@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Connect-Browser.ps1" %*
exit /b %errorlevel%
