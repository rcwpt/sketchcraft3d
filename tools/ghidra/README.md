# Ghidra tools folder

SketchCraft does not download, bundle or install Ghidra or Java.

MODE 1 (existing installation): install Ghidra yourself and point the workbench at its folder (Ghidra Manager > Configure Ghidra folder...), or set GHIDRA_HOME / GHIDRA_INSTALL_DIR. Java is detected from JAVA_HOME, PATH and standard JDK folders, or can be configured in the workbench.

MODE 2 (managed location): place an authorised Ghidra distribution in this folder (or next to the installed executable under tools\ghidra). The workbench scans one level below for support\analyzeHeadless.bat.

Ghidra is launched on demand only. Check Trimble/Ghidra/Java licences before redistributing anything.
