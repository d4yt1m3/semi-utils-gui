# Updater manifests

This branch holds the Tauri updater manifests of Semi-Utils Pro.

Each release publishes one file per version:

    updater/<version>.json

The file name contains the version, so the content of a published manifest
never changes and the updater can cache it forever. The app builds the
download URL from the version it wants to install:

    https://raw.githubusercontent.com/d4yt1m3/semi-utils-gui/latest/updater/<version>.json

The workflow `Build Windows Release Package` writes the manifest of a new
release here. Do not edit the files by hand.

The release page of a tag only carries the installers; the manifest lives
here so that it does not clutter it.
