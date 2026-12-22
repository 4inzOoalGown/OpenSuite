SYNTHETIC TEST FIXTURES

Every file in this folder was written by hand for the OpenLauncher tests.
None was copied from a real installation. App ids, names, paths and sizes are
invented or public catalogue ids used only as sample values. The files follow
the documented or observed plain-text layout of each store:

steam/   Valve KeyValues text (libraryfolders.vdf, appmanifest_*.acf); the binary
         shortcuts.vdf files are built in tests/common/mod.rs
epic/    Epic Games Launcher manifest JSON (*.item)
gog/     GOG goggame-<id>.info JSON and the Linux installer "gameinfo" text
heroic/  Heroic Games Launcher installed.json (legendary and GOG) and library.json
lutris/  Lutris game configuration YAML (<slug>-<timestamp>.yml)
