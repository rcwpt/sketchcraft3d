# Packaging

Build both executables with:

    pwsh -File build.ps1

or manually:

    cargo build --release -p ca-app
    copy target\release\SketchCraft3D.exe dist\
    cargo build --release -p ca-setup
    copy target\release\SketchCraft3D_Setup_x64.exe dist\

SketchCraft3D_Setup_x64.exe is a native per-user installer. It embeds the application executable, copies it to %LOCALAPPDATA%\Programs\SketchCraft3D, writes README.txt, copies itself as Uninstall.exe, creates Desktop and Start Menu shortcuts, and registers an uninstall entry under HKCU.

Command-line switches: --silent, --install-dir <path>, --no-shortcuts, --status-file <path>, --uninstall.

No Ghidra, Java, OpenCascade or SketchUp SDK files are redistributed.
