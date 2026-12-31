@echo off
call "%~dp0pbook.cmd" board %*
if errorlevel 1 pause
