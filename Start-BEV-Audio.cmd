@echo off
setlocal
title BEV Audio
pushd "%~dp0" || exit /b 1
bevaudio.exe --help
echo.
echo Try bevaudio.exe tools or bevaudio.exe drives list. Type exit to close.
cmd.exe /d /k
popd
