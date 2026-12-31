# Pathfinder 1.0.42

- **Archives use the unpacker you actually have.** `.rar` prefers WinRAR / UnRAR when installed, then 7-Zip, NanaZip, PeaZip, or Bandizip. Other archive types follow the same installed-tool scan, including App Paths and common install folders. Listing and extract no longer fail just because 7-Zip is missing.
- **Open With lists installed apps.** The sheet shows the default handler plus recommended apps for that type (WinRAR, VLC, Photos, and so on). Properties and the Type column use the Windows friendly type name when available.
- **Open in default app** is on the archive context menu, so a `.rar` can still launch in WinRAR.
- **More archive types browse in-app:** `.tgz`, `.bz2`, `.zst`, `.cab`, `.iso`, `.jar`, and compound `.tar.*` names.
- **Create tar.gz works** by writing a `.tar` and gzipping it. Extract Here names the folder `backup`, not `backup.tar`.
- **Archive members are read-only.** Delete / rename / new folder inside an archive no longer fake a Recycle Bin success.
- **Dual pane:** Back / Forward / Up, mouse side buttons, Ctrl+L, search, status counts, extract-from-archive, and failed-delete refresh follow the active pane.
- **QoL.** Ctrl+F focuses search. Undo after copy sends the copy to the Recycle Bin. Opening one unencrypted file inside a mixed encrypted archive no longer asks for a password. Archive preview no longer hijacks the other pane.

Download `Pathfinder_1.0.42_x64-setup.exe` for the standard Windows installer, or `Pathfinder_1.0.42_x64_en-US.msi` for Windows Installer deployment.
