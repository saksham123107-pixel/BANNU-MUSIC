@echo off
rem BANU MUSIC — Windows one-click launcher.
rem Builds the engine if needed, starts it, and opens the app window.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\serve-windows.ps1" %*
