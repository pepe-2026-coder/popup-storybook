@echo off
powershell.exe -WindowStyle Hidden -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0pbook.ps1" play "%~1"
