# Pathfinder 1.0.40

- **Documents click stays stable during progressive loads.** Soft-refresh deferral lasts past the OS double-click window (+450ms), folder watchers will not schedule a model replace mid-click, and soft refresh uses a quick rebuild with deferred enrichment.
- **C:\\Users profile listing completes.** Progressive `schedule_full_directory_load` uses the same junction/cloud metadata fallbacks as the first paint (no silent `metadata()` drops), and skipped items are counted.
- **Sidebar User folder.** Quick Access includes your real profile path (username) next to the Home dashboard, with expandable children that keep junctions visible.
- **Localized Documents/Downloads** force list view (Documentos, Scaricati, etc.) so date groups work outside English leaves.

Download `Pathfinder_1.0.40_x64-setup.exe` for the standard Windows installer, or `Pathfinder_1.0.40_x64_en-US.msi` for Windows Installer deployment.
