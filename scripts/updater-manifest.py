"""Write the in-app updater manifest (latest.json) for a release.

    python3 scripts/updater-manifest.py <folder with Botgma_<platform>.<ext>(.sig)> <version> <download url> [<notes file>]

Each signed archive (Botgma_darwin-aarch64.app.tar.gz + .sig, Botgma_linux-x86_64.AppImage…)
becomes a platform entry; the notes are the version's CHANGELOG section. The release workflow
pushes it to botgma/latest.json in the Homebrew tap, where the app reads it (plugins.updater in
crates/botgma-app/tauri.conf.json).
"""
import datetime
import json
import pathlib
import sys

folder, version, base = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/")
notes = pathlib.Path(sys.argv[4]).read_text().strip() if len(sys.argv) > 4 else f"Botgma {version}"
platforms = {}
for sig in sorted(folder.glob("Botgma_*.sig")):
    archive = sig.with_suffix("")
    platform = archive.name.removeprefix("Botgma_").split(".")[0]
    platforms[platform] = {"signature": sig.read_text().strip(), "url": f"{base}/{archive.name}"}
manifest = {
    "version": version,
    "notes": notes,
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": platforms,
}
print(json.dumps(manifest, indent=2))
