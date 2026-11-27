"""Botgma's version: one source of truth, kept in sync and checked (rules: docs/versioning.md).

    python3 scripts/version.py show                          print the version
    python3 scripts/version.py bump <major|minor|patch|X.Y.Z>   new version + its CHANGELOG section
    python3 scripts/version.py check [--tag vX.Y.Z]          versions agree (and match the tag)
    python3 scripts/version.py notes [X.Y.Z]                 a version's CHANGELOG section

The version lives only in the root Cargo.toml ([workspace.package]); the crates inherit it and
Tauri reads it from botgma-app. `mise run version -- <command>` runs this script.
"""
import datetime
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO = ROOT / "Cargo.toml"
CHANGELOG = ROOT / "CHANGELOG.md"
REPO = "https://github.com/lucaslaplanche/Botgma"
# Stable releases only: a tag updates every installed app, so there are no pre-releases.
SEMVER = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)")
WORKSPACE_VERSION = re.compile(r'(\[workspace\.package\][^\[]*?^version = ")([^"]*)(")', re.M | re.S)


def fail(message):
    sys.exit(f"version: {message}")


def read_version():
    match = WORKSPACE_VERSION.search(CARGO.read_text())
    if not match:
        fail("no version in [workspace.package] of Cargo.toml")
    return match.group(2)


def parse(version):
    match = SEMVER.fullmatch(version)
    if not match:
        fail(f"'{version}' is not a stable SemVer version (MAJOR.MINOR.PATCH)")
    return tuple(int(n) for n in match.groups())


def section(text, version):
    """Body of `## [version] …` up to the next `## ` heading or the link definitions."""
    match = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |^\[[^\]]+\]: |\Z)", text, re.M | re.S)
    return match.group(1).strip() if match else None


def workspace_members():
    members = re.search(r"members = \[([^\]]*)\]", CARGO.read_text())
    return [ROOT / m for m in re.findall(r'"([^"]+)"', members.group(1))] if members else []


def check(tag):
    version = read_version()
    parse(version)
    errors = []
    for member in workspace_members():
        manifest = (member / "Cargo.toml").read_text()
        if not re.search(r"^version\.workspace = true$", manifest, re.M):
            errors.append(f"{member.name}/Cargo.toml must use `version.workspace = true`")
        name = re.search(r'^name = "([^"]+)"', manifest, re.M).group(1)
        lock = re.search(rf'^name = "{re.escape(name)}"\nversion = "([^"]+)"', (ROOT / "Cargo.lock").read_text(), re.M)
        if not lock or lock.group(1) != version:
            errors.append(f"Cargo.lock has {name} {lock.group(1) if lock else '(missing)'}, not {version}: run `cargo update --workspace`")
    tauri = (ROOT / "crates/botgma-app/tauri.conf.json").read_text()
    if re.search(r'^\s*"version"\s*:', tauri, re.M):
        errors.append('tauri.conf.json must not set "version": Tauri reads it from Cargo.toml')
    changelog = CHANGELOG.read_text()
    if not re.search(r"^## \[Unreleased\]$", changelog, re.M):
        errors.append("CHANGELOG.md needs an `## [Unreleased]` section")
    heading = re.search(rf"^## \[{re.escape(version)}\] - (\d{{4}}-\d{{2}}-\d{{2}})$", changelog, re.M)
    if not heading:
        errors.append(f"CHANGELOG.md needs a `## [{version}] - YYYY-MM-DD` section")
    elif not section(changelog, version):
        errors.append(f"CHANGELOG.md section {version} is empty")
    if not re.search(rf"^\[{re.escape(version)}\]: ", changelog, re.M):
        errors.append(f"CHANGELOG.md needs the link `[{version}]: …` at the bottom")
    if tag is not None and tag != f"v{version}":
        errors.append(f"tag {tag} is not v{version}, the version in Cargo.toml")
    if errors:
        fail("\n  ".join(["version rules not met:", *errors]))
    print(f"version {version}: Cargo.toml, crates, Cargo.lock and CHANGELOG.md agree" + (f", tag {tag}" if tag else ""))


def bump(level):
    current = read_version()
    major, minor, patch = parse(current)
    new = {
        "major": f"{major + 1}.0.0",
        "minor": f"{major}.{minor + 1}.0",
        "patch": f"{major}.{minor}.{patch + 1}",
    }.get(level, level)
    if parse(new) <= parse(current):
        fail(f"{new} is not above the current version {current}")
    changelog = CHANGELOG.read_text()
    unreleased = section(changelog, "Unreleased")
    if not unreleased:
        fail("the `## [Unreleased]` section of CHANGELOG.md is empty: list the changes first")
    today = datetime.date.today().isoformat()
    changelog = re.sub(
        r"^## \[Unreleased\]\n.*?(?=^## |^\[[^\]]+\]: |\Z)",
        lambda _: f"## [Unreleased]\n\n## [{new}] - {today}\n\n{unreleased}\n\n",
        changelog, count=1, flags=re.M | re.S,
    )
    changelog = re.sub(
        r"^\[Unreleased\]: .*$",
        lambda _: f"[Unreleased]: {REPO}/compare/v{new}...HEAD\n[{new}]: {REPO}/compare/v{current}...v{new}",
        changelog, count=1, flags=re.M,
    )
    CHANGELOG.write_text(changelog)
    CARGO.write_text(WORKSPACE_VERSION.sub(lambda m: m.group(1) + new + m.group(3), CARGO.read_text(), count=1))
    # The lock file records the workspace crates' versions; refresh only those.
    subprocess.run(["cargo", "update", "--workspace", "--quiet"], cwd=ROOT, check=True)
    check(None)
    print(f"{current} → {new}. Commit it in a pull request; once merged, tag main with v{new}.")


def main(args):
    command = args[0] if args else "show"
    if command == "show" and len(args) <= 1:
        print(read_version())
    elif command == "bump" and len(args) == 2:
        bump(args[1])
    elif command == "check" and len(args) == 1:
        check(None)
    elif command == "check" and len(args) == 3 and args[1] == "--tag":
        check(args[2])
    elif command == "notes" and len(args) <= 2:
        version = args[1] if len(args) == 2 else read_version()
        notes = section(CHANGELOG.read_text(), version)
        if not notes:
            fail(f"no CHANGELOG.md section for {version}")
        print(notes)
    else:
        fail("usage: version.py show | bump <major|minor|patch|X.Y.Z> | check [--tag vX.Y.Z] | notes [X.Y.Z]")


if __name__ == "__main__":
    main(sys.argv[1:])
