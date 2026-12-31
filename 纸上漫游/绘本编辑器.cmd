@echo off
if "%~1"=="" (
  call "%~dp0pbook.cmd" projects
  pause
  exit /b
)
call "%~dp0pbook.cmd" %*
exit /b %errorlevel%
