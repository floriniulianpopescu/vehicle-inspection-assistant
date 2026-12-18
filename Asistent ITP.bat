@echo off
rem Opens the assistant. Double-click it. It works from wherever the project folder is.
rem The first time, and after new code was pulled, it builds the app before opening it.
setlocal
title Asistent ITP
cd /d "%~dp0"

set "EXE=src-tauri\target\release\vehicle-inspection-assistant.exe"
set "MARK=src-tauri\target\release\built-from.txt"
set "CODE="
set "BUILT="
for /f %%c in ('git rev-parse HEAD 2^>nul') do set "CODE=%%c"
if exist "%MARK%" set /p BUILT=<"%MARK%"

if not exist "%EXE%" goto build
rem Without git there is no telling whether the code is newer: open what is there.
if not defined CODE goto open
if "%CODE%"=="%BUILT%" goto open

:build
echo ============================================
echo    Asistent ITP: se pregateste versiunea noua
echo ============================================
echo.
echo Poate dura cateva minute. Nu inchideti fereastra.
echo.
where bun >nul 2>nul
if errorlevel 1 (
    echo [EROARE] Bun nu este instalat pe acest calculator.
    goto fail
)
where cargo >nul 2>nul
if errorlevel 1 (
    echo [EROARE] Rust nu este instalat pe acest calculator.
    goto fail
)
call bun install --frozen-lockfile
if errorlevel 1 goto fail
rem The old version may still be in the tray. Its file cannot be replaced while it runs.
taskkill /f /im vehicle-inspection-assistant.exe >nul 2>nul
call bun run tauri build --no-bundle
if errorlevel 1 goto fail
if not exist "%EXE%" goto fail
if defined CODE >"%MARK%" echo %CODE%

:open
start "" "%EXE%"
endlocal
exit /b 0

:fail
echo.
echo [EROARE] Versiunea noua nu a putut fi pregatita. Trimiteti o poza cu aceasta fereastra.
echo.
pause
endlocal
exit /b 1
