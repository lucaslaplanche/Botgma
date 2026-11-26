"""Write the in-app updater manifest (latest.json) for a release.

    python3 scripts/updater-manifest.py <folder with Botgma_<platform>.<ext>(.sig)> <tag> <download url>

Each signed archive (Botgma_darwin-aarch64.app.tar.gz + .sig, Botgma_linux-x86_64.AppImage…)
becomes a platform entry; Tauri's updater reads this file from the latest release.
"""
import datetime
import json
import pathlib
import sys

folder, tag, base = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3].rstrip("/")
platforms = {}
for sig in sorted(folder.glob("Botgma_*.sig")):
    archive = sig.with_suffix("")
    platform = archive.name.removeprefix("Botgma_").split(".")[0]
    platforms[platform] = {"signature": sig.read_text().strip(), "url": f"{base}/{archive.name}"}
manifest = {
    "version": tag.removeprefix("v"),
    "notes": f"Botgma {tag}",
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": platforms,
}
print(json.dumps(manifest, indent=2))
