@echo off
setlocal
chcp 65001 >nul
title DSH Relay
node "%~dp0..\relay.mjs" manage
if errorlevel 1 (
  pause
  exit /b 1
)
timeout /t 6 >nul
