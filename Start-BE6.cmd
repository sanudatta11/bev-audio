@echo off
setlocal
pushd "%~dp0" || exit /b 1
be6.exe --help
echo.
echo Try be6.exe tools or be6.exe drives list. Type exit to close.
cmd.exe /d /k
popd
