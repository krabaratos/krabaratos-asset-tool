@echo off
rem Builds the Krabaratos Asset Tool for Windows.
rem
rem   build.bat            install check, build, copy the program to ..\dist
rem   build.bat --test     run the tests first, then build
rem
rem The result is one self-contained file: ..\dist\KrabaratosAssetTool.exe
setlocal enabledelayedexpansion
title Build Krabaratos Asset Tool (Windows)

rem Work from the project folder (the one above this script).
pushd "%~dp0.." || (echo Cannot find the project folder. & pause & exit /b 1)

echo == Krabaratos Asset Tool - Windows build ==

rem 1. Rust -------------------------------------------------------------------
where cargo >nul 2>nul
if errorlevel 1 if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if errorlevel 1 (
    echo.
    echo Rust is not installed yet.
    echo Install it with one of these, then run build.bat again:
    echo     winget install --id Rustlang.Rustup -e
    echo     or download https://win.rustup.rs/x86_64 and run rustup-init.exe
    echo.
    popd
    pause
    exit /b 1
)
for /f "delims=" %%v in ('rustc --version') do echo Using %%v

rem 2. Tests (optional) -------------------------------------------------------
if /i "%~1"=="--test" (
    echo Running the tests...
    cargo test --release
    if errorlevel 1 (
        echo The tests failed - stopping here.
        popd
        pause
        exit /b 1
    )
)

rem 3. Icon -------------------------------------------------------------------
rem build.rs puts icon.ico into the .exe, so Explorer and the taskbar show it.
if exist "icon.ico" (
    echo Icon: icon.ico
) else (
    echo Icon: icon.ico is missing - the .exe will get the default Windows icon.
    echo       Put your icon at icon.ico in this folder and run build.bat again.
)

rem 4. Build ------------------------------------------------------------------
echo Building in release mode ^(the first build takes a few minutes^)...
cargo build --release
if errorlevel 1 (
    echo.
    echo Build failed.
    echo If the message says "linker `link.exe` not found", the Microsoft C++ build
    echo tools are missing. Install them with:
    echo     winget install --id Microsoft.VisualStudio.2022.BuildTools -e
    echo and tick "Desktop development with C++" in the Visual Studio Installer.
    echo See README.txt for the MinGW alternative.
    popd
    pause
    exit /b 1
)

rem 5. Copy the result --------------------------------------------------------
if not exist dist mkdir dist
copy /Y target\release\krabaratos.exe dist\KrabaratosAssetTool.exe >nul
if errorlevel 1 (
    echo Could not copy the program to the dist folder.
    popd
    pause
    exit /b 1
)

echo.
echo Done: %CD%\dist\KrabaratosAssetTool.exe
echo Double-click it to start the tool.
popd
pause
