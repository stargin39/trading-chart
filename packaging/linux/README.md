# Linux desktop installation

From the repository root, run:

```sh
sh packaging/linux/install.sh
```

The installer builds the release binary and installs it to `~/.local/bin`, the
desktop launcher to `~/.local/share/applications`, and the RustChart SVG icon
to the hicolor icon theme. Ensure `~/.local/bin` is on your PATH if you want
to launch RustChart from a terminal.

If a previous launcher is still pinned with the old generic icon, unpin it and
launch RustChart once from the application menu so the desktop shell refreshes
the desktop-file association.
