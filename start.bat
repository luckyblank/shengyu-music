@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "NO_PAUSE="
set "START_ARGS="

:parse_args
if "%~1"=="" goto run
if /i "%~1"=="--no-pause" goto no_pause
if /i "%~1"=="-Check" goto check
if /i "%~1"=="-BuildOnly" goto build_only
echo [ERROR] Unknown option.
echo Usage: start.bat [--no-pause] [-Check ^| -BuildOnly]
set "EXIT_CODE=2"
goto failed

:no_pause
set "NO_PAUSE=1"
shift /1
goto parse_args

:check
set "START_ARGS=%START_ARGS% -Check"
shift /1
goto parse_args

:build_only
set "START_ARGS=%START_ARGS% -BuildOnly"
shift /1
goto parse_args

:run
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\start-project.ps1" %START_ARGS%
set "EXIT_CODE=%ERRORLEVEL%"
if "%EXIT_CODE%"=="0" exit /b 0

:failed
if not defined NO_PAUSE pause
exit /b %EXIT_CODE%
