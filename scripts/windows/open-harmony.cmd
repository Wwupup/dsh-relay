@echo off
setlocal
if not defined DEVECO_HOME if exist "%~dp0..\..\mobile\deveco.local.txt" set /p DEVECO_HOME=<"%~dp0..\..\mobile\deveco.local.txt"
if not defined DEVECO_HOME set "DEVECO_HOME=%ProgramFiles%\Huawei\DevEco Studio"
set "IDE=%DEVECO_HOME%\bin\devecostudio64.exe"
if not exist "%IDE%" (
  echo DevEco Studio not found: %IDE%
  pause
  exit /b 1
)
if not exist "%~dp0..\..\mobile\harmony\entry\libs\arm64-v8a\librelay.so" goto build
if exist "%~dp0..\..\mobile\harmony\build-profile.json5" goto open
:build
pwsh.exe -NoProfile -File "%~dp0..\..\mobile\build-harmony.ps1" -Studio "%DEVECO_HOME%"
if errorlevel 1 (
  pause
  exit /b 1
)
:open
start "" "%IDE%" "%~dp0..\..\mobile\harmony"
