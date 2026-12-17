@echo off
title FERNET - medicion
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fernet.ps1" -Medir %*
pause
