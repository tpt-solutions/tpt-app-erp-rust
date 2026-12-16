@echo off
rem Double-click to start TPT ERP locally (erp-server + the app with every module + a sign-in token).
rem Details: scripts\start-local.ps1. The window stays open only if the start failed.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start-local.ps1" %*
if errorlevel 1 pause
