Krabaratos Asset Tool - Linux build
===================================

This folder holds everything needed to build the Linux version of the
Krabaratos Asset Tool from source.

The build produces ONE self-contained file: dist/KrabaratosAssetTool.
The block textures (textures.zip), the fonts and the window icon are compiled
into the binary, so nothing else has to be copied next to it.


What you need
-------------
1. Rust (stable), installed with rustup - Step 1.
2. A C compiler and pkg-config - Step 2.
3. The Wayland / EGL / OpenGL development files - Step 2.


Step 1 - Install Rust
---------------------
Open a terminal and run:

    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Press 1 and Enter to take the default (stable) toolchain, then load it into the
terminal you are using:

    source "$HOME/.cargo/env"

Check that it works:

    rustc --version
    cargo --version

(You can also use your distro's Rust, e.g. "sudo dnf install rust cargo", but
rustup is recommended because it is the toolchain this project is built with.)


Step 2 - Install the system packages
------------------------------------
Fedora / RHEL:

    sudo dnf install gcc pkgconf-pkg-config wayland-devel libxkbcommon-devel \
        mesa-libEGL-devel mesa-libGL-devel libX11-devel libXcursor-devel \
        libXi-devel libXrandr-devel

Ubuntu / Debian / Mint:

    sudo apt update
    sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
        libegl1-mesa-dev libgl1-mesa-dev libx11-dev libxcursor-dev libxi-dev \
        libxrandr-dev

Arch / Manjaro:

    sudo pacman -S base-devel pkgconf wayland libxkbcommon mesa libx11 \
        libxcursor libxi libxrandr


Step 3 - Build
--------------
From this folder run:

    ./build.sh

The script will:
  - install Rust with rustup if cargo is missing,
  - check that the tools from Step 2 are there,
  - build the program in release mode,
  - copy the result to  ../dist/KrabaratosAssetTool

If the file is not executable yet:

    chmod +x build.sh
    ./build.sh

To run the test suite before building:

    ./build.sh --test

Building by hand does the same thing:

    cd ..                                  # the folder with Cargo.toml
    cargo build --release
    mkdir -p dist
    cp target/release/krabaratos dist/KrabaratosAssetTool


Step 4 - Run it
---------------
    ../dist/KrabaratosAssetTool

or double-click it in your file manager. It needs a desktop session
(Wayland or X11) with OpenGL - Mesa works fine.


The program icon
----------------
Two files in the project folder hold the icon:

    icon.png     the icon of the program - compiled into the binary
    icon.ico     used by the Windows build only (see build-windows)

How the icon shows up depends on your desktop session:

  X11 (and XWayland)
      The program sets its own window icon from icon.png, so the window, the
      taskbar and Alt+Tab show it straight away - also with "cargo run".

  Wayland (GNOME, KDE, Sway ... - the default on Fedora)
      Wayland has no way for a program to set its own window icon. The desktop
      looks for a .desktop file whose name matches the program's app id, which
      is KrabaratosAssetTool, and takes the icon from there.

      build.sh writes that file for you, so install it once:

          cp ../dist/KrabaratosAssetTool.desktop ~/.local/share/applications/

      From then on the dock, the top bar and the application menu show the
      Krabaratos icon - even when you start the program with "cargo run".

The launcher and the icon copy in dist:

    dist/KrabaratosAssetTool.png        a copy of icon.png
    dist/KrabaratosAssetTool.desktop    the menu entry (Exec= and Icon= use
                                        absolute paths)

If you move the dist folder, run build.sh again to refresh the paths.
To change the icon: replace icon.png, run build.sh again, then
"cp ../dist/KrabaratosAssetTool.desktop ~/.local/share/applications/" once more
(and if your desktop still shows the old picture: gtk-update-icon-cache or log
out and back in - the icon cache is per session).


Troubleshooting
---------------
"pkg-config: command not found"
"failed to run custom build command for `wayland-sys`"
    Install the packages from Step 2. On Fedora the package is
    pkgconf-pkg-config, on Ubuntu/Debian it is pkg-config.

"error: linker `cc` not found"
    Install gcc (Fedora) or build-essential (Ubuntu/Debian).

The window stays black, or the program exits straight away
    Update your graphics driver, and run it from a terminal to see the message:

        ../dist/KrabaratosAssetTool

Double-clicking does nothing
    Some file managers refuse to run files from "untrusted" folders. Run it once
    from a terminal (build.sh already sets the executable bit).

Building again after changing the code
    Just run ./build.sh again - only the changed parts are rebuilt.
    To clean everything:  cd .. && cargo clean


Where things are
----------------
    build-linux/build.sh      this build script
    build-linux/README.txt    this file
    Cargo.toml                the Rust project manifest
    build.rs                  Windows icon linking (does nothing on Linux)
    src/                      the source code
    textures.zip              block textures (compiled into the binary)
    fonts/                    Roboto (compiled into the binary)
    icon.png                  window icon (compiled into the binary)
    icon.ico                  program icon for the Windows build
    dist/                     build output, created by build.sh
