@echo off
setlocal
if not exist "%~dp0aegis.exe" (
  echo aegis.exe is missing from this folder.
  exit /b 1
)
if not exist "%~dp0Browser-Native-Host.json" (
  echo Browser-Native-Host.json is missing from this folder.
  exit /b 1
)
set "HOST_MANIFEST=%~dp0Browser-Native-Host.json"
"%SystemRoot%\System32\reg.exe" add "HKCU\Software\Google\Chrome\NativeMessagingHosts\app.aegis.vault" /ve /t REG_SZ /d "%HOST_MANIFEST%" /f
if errorlevel 1 exit /b 1
"%SystemRoot%\System32\reg.exe" add "HKCU\Software\Microsoft\Edge\NativeMessagingHosts\app.aegis.vault" /ve /t REG_SZ /d "%HOST_MANIFEST%" /f
if errorlevel 1 exit /b 1
"%SystemRoot%\System32\reg.exe" add "HKCU\Software\Chromium\NativeMessagingHosts\app.aegis.vault" /ve /t REG_SZ /d "%HOST_MANIFEST%" /f
if errorlevel 1 exit /b 1
echo Aegis is connected for Chromium browsers (Chrome, Edge, Brave, Vivaldi, Opera, Chromium).
echo Reload the Aegis extension in your browser's extensions page (e.g. chrome://extensions or brave://extensions).
