Krabaratos Asset Tool - Windows build
=====================================

This folder holds everything needed to build the Windows version of the
Krabaratos Asset Tool from source.

The build produces ONE self-contained file: dist\KrabaratosAssetTool.exe
No installer and no extra files are needed - the block textures (textures.zip),
the fonts and the window icon are compiled into the .exe.


What you need
-------------
1. Rust (stable, 64-bit), installed with rustup - Step 1.
2. The Microsoft C++ build tools (the linker and the Windows SDK) - Step 2.


Step 1 - Install Rust
---------------------
Open PowerShell or Command Prompt and run:

    winget install --id Rustlang.Rustup -e

or download and run the installer from:

    https://win.rustup.rs/x86_64

When rustup asks which toolchain to use, press Enter for the default
(x86_64-pc-windows-msvc). Close and reopen the terminal afterwards, then check:

    rustc --version
    cargo --version

If rustup warns that no C++ linker was found, do Step 2 and then run:

    rustup default stable-msvc


Step 2 - Install the C++ build tools
------------------------------------
If you already have Visual Studio 2019 or 2022 with the
"Desktop development with C++" workload, skip this step.

Otherwise:

    winget install --id Microsoft.VisualStudio.2022.BuildTools -e

Then open "Visual Studio Installer" -> Modify -> tick
"Desktop development with C++" (it installs MSVC, the Windows SDK and link.exe).

Alternative without Visual Studio (MinGW):

    winget install --id BrewSystem.MinGW -e        (or install MSYS2 / w64devkit)
    rustup default stable-x86_64-pc-windows-gnu

  Then build with the GNU toolchain:
    cargo build --release --target x86_64-pc-windows-gnu
    copy target\x86_64-pc-windows-gnu\release\krabaratos.exe dist\KrabaratosAssetTool.exe


Step 3 - Build
--------------
Double-click build.bat, or run it from a terminal:

    build.bat

The script will:
  - check that Rust is installed,
  - build the program in release mode,
  - copy the result to  ..\dist\KrabaratosAssetTool.exe

To run the test suite before building:

    build.bat --test

Building by hand does the same thing:

    cd ..                                  (the folder with Cargo.toml)
    cargo build --release
    if not exist dist mkdir dist
    copy target\release\krabaratos.exe dist\KrabaratosAssetTool.exe


Step 4 - Run it
---------------
    ..\dist\KrabaratosAssetTool.exe

The release build is a windowed program, so no console window opens.


The program icon
----------------
Two files in the project folder hold the icon:

    icon.ico     the icon of the .exe itself (Explorer, taskbar, shortcuts)
    icon.png     the icon of the window while the program runs

Nothing has to be done by hand: build.rs (in the project folder) turns icon.ico
into a Windows resource and links it into the program, so every build picks it
up automatically. It uses rc.exe from the Windows SDK (installed with the C++
build tools) or windres when you build with the MinGW toolchain. If neither is
found, the build still succeeds - cargo prints a warning and the .exe keeps the
default Windows icon.

To change the icon: replace icon.ico (and icon.png for the window), then run
build.bat again - only the program is rebuilt, so it takes seconds.

The C++ build tools come with the SDK that provides rc.exe. If you see
"warning: could not turn icon.ico into a resource", run the build from the
"x64 Native Tools Command Prompt for VS 2022" (it puts rc.exe on the PATH) or
just build again after installing the build tools.


Troubleshooting
---------------
"error: linker `link.exe` not found"
    The Microsoft C++ build tools are missing - see Step 2. Reopen the
    terminal after installing them.

"note: rustc 1.xx is not supported by the following package" or a build
failure inside the msvc crates
    Update Rust:  rustup update stable

Windows protected your PC (SmartScreen)
    That is normal for programs that are not signed. Click "More info" ->
    "Run anyway".

The program opens and closes straight away
    Start it from Command Prompt so the message stays visible:

        cd ..\dist
        KrabaratosAssetTool.exe

Antivirus deletes the built .exe
    Add the project folder (or dist) to the antivirus exclusions, then build again.

Building a Windows version from Linux or macOS
    Cross compiling a GUI program is fiddly. The reliable way is to run
    build.bat on a Windows machine or a Windows virtual machine.


Where things are
----------------
    build-windows\build.bat      this build script
    build-windows\README.txt     this file
    Cargo.toml                   the Rust project manifest
    build.rs                     links icon.ico into the .exe
    src\                         the source code
    textures.zip                 block textures (compiled into the .exe)
    fonts\                       Roboto (compiled into the .exe)
    icon.ico                     program icon, put into the .exe by build.rs
    icon.png                     window icon (compiled into the .exe)
    dist\                        build output, created by build.bat
