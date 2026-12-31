@echo off
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0pbook.ps1" %*
exit /b %errorlevel%
