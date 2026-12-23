# Changelog

All notable changes to RCleaner are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

Add every user-facing change to **Unreleased** as you make it. When a version
is released, `scripts/release.ps1` moves those notes under the new version and
GitHub publishes them as the release notes (see
[docs/BUILD.md](docs/BUILD.md#releases)).

Sections: `Added`, `Changed`, `Fixed`, `Removed`, `Security`.

## [Unreleased]

## [0.1.8] - 2026-12-22

### Changed

- While Cleanup analyzes you can see it working: which cleaners are running,
  the folder being checked, how many files so far and the time. If one takes
  long, it says why.

### Fixed

- Analyzing with pnpm, Bun or uv got stuck near the end for minutes (since
  0.1.7), and deleting those folders was slow too. Both are as fast as before
  again; in folders with thousands of files, the space you get back is worked
  out from the largest files and a sample of the rest.

## [0.1.7] - 2026-12-22

### Added

- **Startup** now lists Microsoft Store apps too, and turns them on or off
  like Task Manager does.
- **Steam** libraries on other drives are found (shader cache).
- A short message confirms things you can't see happen (path copied, folder
  excluded), with **Undo** for exclusions.
- Keyboard: Ctrl+1…6 opens each section and Ctrl+F jumps to the filter. Focus
  is always visible and stays inside the open dialog.
- If you quit while something is being deleted, RCleaner asks first and stops
  cleanly instead of leaving it halfway.

### Changed

- **The window always opens centered**, at its normal size or smaller if the
  screen is small. It no longer remembers where you left it.
- **The interface adapts to small and short windows** (down to 640 × 460) and
  to very wide ones: narrower menu, smaller buttons, rearranged lists.
- New micro-animations: the menu highlight slides between sections, figures
  count up, lists unfold, dialogs and notices ease in and out. All of them are
  off when Windows' animation effects are off.
- Download caches (pip, uv, Poetry, npm, Yarn, Bun, Go, NuGet) are now
  **Moderate** and no longer preselected: they don't come back without
  downloading again.
- The automatic check on Overview never runs the slow DISM analysis. Cleanup
  tells you when it's still pending, and that analysis can now be stopped.
- `node_modules` made of hard links (pnpm, Bun, uv) show the space you would
  really get back.
- Overview highlights the drive Windows is on, even when it isn't C:.

### Fixed

- **Exclusions** are checked again at the moment of deleting, in every section.
  A folder that contains an excluded one can't be deleted, and excluding a
  folder also unmarks what's inside it.
- **Damaged settings** no longer silently reset your exclusions: the last good
  copy is restored, or you're told that it couldn't be. `rcl clean --yes`
  refuses to run in the second case.
- Poetry's virtual environments and Maven artifacts you built yourself were
  offered as if they were download caches.
- Folders moved to another drive or to OneDrive (Documents, Desktop…) are now
  protected like the originals, and so are the folders that contain them.
- Stopping a cleanup left some items running, or listed as cleaned when they
  hadn't been touched.
- Duplicates checks each file again before deleting it: one that changed since
  the search, or that turns out to be the last copy, is kept.
- Ollama: nothing is deleted if a model's manifest can't be read (its layers
  could belong to another model).
- Previous Windows: links inside `Windows.old` are removed before changing
  permissions, so folders outside it are never affected.
- A custom mode could overwrite another one with the same name.
- Space: starting an analysis while another was running could show the wrong
  drive. "See all drives" and "New search" (Duplicates) no longer bring back
  the old result.
- Overview kept offering what had just been cleaned, and "Check again" only
  refreshed part of the page.
- Settings: canceling the change of the deletion log size left the menu
  showing the new value.
- Pressing F5 or Ctrl+R reloaded the window and lost what was on screen.
- No more black flash when opening the window with the light theme.
- Recently installed or copied files were treated as old because of their
  original date.

### Security

- Windows tools (DISM, icacls, sc, schtasks, PowerShell, Explorer) are run by
  their full path, never from the current folder.

## [0.1.6] - 2026-11-27

### Changed

- **Superseded Windows updates** (DISM) are no longer analyzed by the Deep
  mode unless you tick "Include superseded Windows updates" under the mode
  picker in Cleanup: the analysis takes 2–10 minutes and can't be cancelled
  halfway.
- The big Analyze/Search button now has a gently pulsing border while it's
  waiting to be pressed (still with reduced motion).

### Fixed

- The window could open taller than the screen (or partly off it, after a
  monitor change), hiding the bottom buttons behind the taskbar. It's now kept
  inside the visible area.
- Overview warned about a "previous Windows installation" for a few KB of
  update leftovers. It now shows the real size and only warns from 500 MB.
- Previous Windows: if `Windows.old` still holds personal files (Documents,
  Desktop, Pictures…), the item now warns before you delete them.
- Startup: a row no longer jumps to another place when you turn it on or off;
  a service's start type goes back to its real value if the change fails;
  tasks that need administrator say so instead of showing Windows' error.
- Overview: "Review" on a full Recycle Bin opens an analysis that includes it.

## [0.1.5] - 2026-11-27

### Fixed

- The Startup list (and long pages in Settings and Exclusions) couldn't be
  scrolled: the list shrank to the window height instead of scrolling. A new
  test checks every view for this layout mistake.

## [0.1.4] - 2026-11-27

### Added

- **Startup** tab: programs that open when you sign in, scheduled tasks and
  third-party services. Turn them off or on (or set a service to manual)
  without deleting anything, the same way Task Manager does.
- Cleanup: **Previous Windows** (`Windows.old` and update leftovers, usually
  10–30 GB) and **Superseded Windows updates** (WinSxS, with Windows' DISM).
  Both need administrator and are never preselected.
- README: an **"Is it safe?"** section explaining what RCleaner will and will
  never touch.

### Changed

- New **Overview**, in the style of Windows 11's Storage settings: the system
  drive with what can be freed safely marked on its bar, a quick clean button,
  plain suggestion rows only when there's something to do (low disk space,
  previous Windows, a full Recycle Bin, many startup programs, admin-only
  space, updates) and your other drives. No score, activity feed or chart.

## [0.1.3] - 2026-11-27

### Added

- **Exclusions** tab in the sidebar: every excluded folder with its size,
  plus add, remove and show in Explorer.
- Space: **Analyze again** button that rescans and returns to the folder you
  were in, and a visible **Change drive** menu.
- Space › Types: clicking a file type lists the largest files of that type.
- Deletion log: choose how many entries to keep (or none) and clear it; both
  ask for confirmation before deleting entries.
- **Automatic updates**: RCleaner checks GitHub for a new version on start
  (can be turned off in Settings › About) and installs it with one click;
  the portable version links to the download instead.
- The installer is in **English** too: a single setup that asks which
  language to use.
- Optional **browser cookies and history** (Settings › Security). Off by
  default, never marked automatically; passwords, bookmarks and forms are
  never touched.
- The window remembers its size, position and maximized state, also when it
  comes back from the tray.

### Changed

- Hovering the radial chart or the treemap highlights that item in the list
  and dims the rest.
- Cleanup shows which drives it looks at and how much is selected on each.
- Cleanup groups browsers: each browser is one entry with its own list of
  options, which can be marked or collapsed together.
- "All" and group checkboxes never mark user data (cookies, history, models).

### Removed

- The MSI installer: the setup (`…-setup.exe`) covers every language in one
  file. If you installed an MSI version, uninstall it before installing this
  one (Settings › Apps), or you'll have two copies.

### Fixed

- Menus opened near the right edge of the window were cut off.
- Home: the total freed showed the plural text for a single cleanup's key.

## [0.1.2] - 2026-11-27

### Added

- Portable `RCleaner_<version>_x64-portable.exe` in every release: runs
  without installing (uses the WebView2 that ships with Windows 10/11).

## [0.1.1] - 2026-11-26

### Changed

- Installers are now a few MB instead of ~285 MB: they no longer carry the
  full WebView2 installer. WebView2 already ships with Windows 10/11; if it is
  missing, the installer downloads it.

## [0.1.0] - 2026-11-26

### Added

- Cleaning engine with parallel scanning, safe deletion (Recycle Bin or
  permanent), TOML cleaning modes, settings and history.
- 37 cleaners: Windows system, browsers, developer tools and AI tools.
- `rcl` command-line interface.
- Desktop app (Tauri 2 + Svelte 5) with a frameless window, light/dark/system
  theme and English/Spanish translations.
- **Space**: disk analyzer with a radial chart and a WinDirStat-style treemap.
- **Duplicates**: duplicate file finder (BLAKE3).
- Windows file, drive and app icons, plus Material Icon Theme icons for
  well-known development folders.
- MSI and EXE installers that bundle WebView2 and the C runtime, so they work
  on a clean Windows install.
- New **Home**: health score with checks, what can be cleaned by category,
  drives, recent activity, space freed per week and a quick clean button.
- First-run wizard (language, theme, behaviour) and a loading screen.
- System tray: minimizing closes the window and leaves RCleaner in the tray
  using a few MB of memory; reopening restores it.
- Background mode: analyzes periodically (read-only) and shows a Windows
  notification when the safe junk passes a threshold. Optional start with
  Windows.
- Single instance: opening RCleaner again brings up the running window.
- Option to always run as administrator.
- Right-click menus everywhere (rows, charts, drives, text fields) instead of
  the WebView menu: open, show in Explorer, copy path, add to or remove from
  exclusions, mark for deletion.
- Excluded folders are shown in their own colour in Space and the results.
- Deleting shows the path being removed and its progress; after a cleanup the
  list of what was removed can be expanded.
- Space and Duplicates ask on **Continue** whether to use the Recycle Bin or
  delete permanently.
- Deletion log (`deleted.log`) with everything RCleaner removed, viewable from
  Settings and Home.
- Mouse back/forward buttons and Alt+Left/Right navigate between views.
- **About** page with project links and contributors.

### Changed

- "N more" in confirmation dialogs is clickable and shows the full list.
- The radial chart and long folder paths adapt to small windows without
  overlapping other elements.

### Security

- Files Windows needs (hiberfil.sys, pagefile.sys, swapfile.sys, the registry,
  the Recycle Bin, Windows.old, base folders and system files) can never be
  deleted from Space or Duplicates.
- System files are shown but locked even as administrator. They can only be
  unlocked with the "Allow system files" setting, and every such selection
  asks the user to accept responsibility first.
- `#![forbid(unsafe_code)]` in every crate except `crp-platform`, the only one
  that calls the Windows API.

[Unreleased]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.8...HEAD
[0.1.8]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/CristopherPaiz/RCleaner/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/CristopherPaiz/RCleaner/releases/tag/v0.1.0
