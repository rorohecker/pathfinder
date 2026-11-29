# Pathfinder 1.0.39

- **Documents click/double-click (GitHub under date groups).** Mouse selection no longer scrolls the virtualized list, and preview updates wait out the OS double-click window so the file list cannot resize and recycle rows between click 1 and click 2. Folder drag-arm is 650ms; enrichment pauses while a click may still become an open.
- **C:\\Users profile folders show again.** Directory listing falls back through `symlink_metadata` and `file_type()` when followed metadata fails (OneDrive / junction redirects), trusts `read_dir` over `exists()`/`is_dir()`, and navigates directory-like symlinks instead of ShellExecute. Empty/access-denied folders explain skips instead of looking blank.
- **QoL.** Clearer empty-state copy when items are blocked; soft refresh keeps the same messaging; keyboard arrow keys still scroll the selection into view.

Download `Pathfinder_1.0.39_x64-setup.exe` for the standard Windows installer, or `Pathfinder_1.0.39_x64_en-US.msi` for Windows Installer deployment.
