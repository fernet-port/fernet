@echo off
title FERNET
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0fernet.ps1" %*
pause
