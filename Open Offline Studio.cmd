@echo off
setlocal
if not defined LOCALAPPDATA exit /b 1
set "STUDIO=%LOCALAPPDATA%\VodkaEdit\Studio"
set "VODKAEDIT_CONFIG_DIR=%STUDIO%\settings"
set "VODKAEDIT_MAP_DIR=%STUDIO%\terrain"
set "EDITOR=%~dp0editor\target\release\VodkaEdit.exe"
if not exist "%EDITOR%" (
    echo Build the release editor first. See docs\ACCEPTANCE_TESTS.md.
    pause
    exit /b 1
)
if not exist "%STUDIO%\Projects" mkdir "%STUDIO%\Projects"
if not exist "%STUDIO%\Projects" exit /b 1
if not exist "%STUDIO%\terrain" (
    start "" /wait "%EDITOR%" --fake-map "%STUDIO%\terrain" --tiles 3
    if errorlevel 1 exit /b 1
)
start "" "%EDITOR%" "%STUDIO%\Projects"
