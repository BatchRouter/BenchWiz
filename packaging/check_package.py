"""Check a portable archive, its commands, and the install scripts with local copies of the release downloads.

BuildWiz runs it after it checked the installers.
"""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
COMMANDS = ("bwiz", "benchwiz")


SHELL_DOWNLOAD = """#!/bin/sh
set -eu
while [ "$1" != --output ]; do shift; done
shift
case "$2" in
    "$WIZ_RELEASE_URL/"*) cp "$WIZ_RELEASE_FILES/${2##*/}" "$1" ;;
    *) exit 2 ;;
esac
"""

POWERSHELL_DOWNLOAD = r"""
$ErrorActionPreference = 'Stop'
function curl.exe {
    $location = $args[-1]
    if (!$location.StartsWith($env:WIZ_RELEASE_URL + '/')) { throw "Unexpected URL $location" }
    $name = ([uri] $location).Segments[-1]
    Copy-Item -LiteralPath (Join-Path $env:WIZ_RELEASE_FILES $name) -Destination $args[-2]
    $global:LASTEXITCODE = 0
}
& $env:WIZ_INSTALLER $env:WIZ_TAG -NoPath
$shortcutPath = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\BenchWiz.lnk'
if (!(Test-Path -LiteralPath $shortcutPath -PathType Leaf)) { throw 'BenchWiz shortcut is missing.' }
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$expected = Join-Path $env:LOCALAPPDATA 'BenchWiz\bwiz.exe'
if ($shortcut.TargetPath -ne $expected -or $shortcut.Arguments -ne 'desktop') {
    throw 'BenchWiz shortcut does not launch bwiz desktop.'
}
"""


def binary_name(target, command):
    return f"{command}.exe" if "-windows-" in target else command


def check_architecture(binary, target):
    arm = target.startswith("aarch64-")
    if "-windows-" in target:
        if len(binary) < 64 or not binary.startswith(b"MZ"):
            raise ValueError(f"Expected a Windows executable for {target}")
        offset = struct.unpack_from("<I", binary, 60)[0]
        compatible = binary[offset:offset + 6] == b"PE\0\0" + (b"\x64\xaa" if arm else b"\x64\x86")
    elif "-linux-" in target:
        compatible = binary.startswith(b"\x7fELF\x02\x01") and binary[18:20] == (b"\xb7\x00" if arm else b"\x3e\x00")
    else:
        cpu = 0x0100000C if arm else 0x01000007
        compatible = binary.startswith(struct.pack("<II", 0xFEEDFACF, cpu))
    if not compatible:
        raise ValueError(f"Executable architecture does not match {target}")


def checked_contents(path, target):
    executables = {binary_name(target, command) for command in (*COMMANDS, "benchwiz-desktop")}
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            contents = {entry.filename: archive.read(entry) for entry in archive.infolist()}
    else:
        with tarfile.open(path, "r:gz") as archive:
            entries = archive.getmembers()
            if any(not entry.isfile() for entry in entries) or any(stat.S_IMODE(archive.getmember(name).mode) != 0o755 for name in executables):
                raise ValueError(f"Invalid file type or executable mode in {path.name}")
            contents = {entry.name: archive.extractfile(entry).read() for entry in entries}
    if any("/" in name or "\\" in name for name in contents) or not executables | {"LICENSE", "THIRD-PARTY-NOTICES.txt"} <= contents.keys():
        raise ValueError(f"Unexpected entries in {path.name}: {sorted(contents)}")
    for executable in executables:
        check_architecture(contents[executable], target)
    expected_license = (ROOT / "LICENSE").read_bytes().replace(b"\r\n", b"\n")
    if any(not body for body in contents.values()) or contents["LICENSE"].replace(b"\r\n", b"\n") != expected_license:
        raise ValueError(f"Empty file or incorrect project license in {path.name}")
    return contents


def check_commands(contents, target, version):
    with tempfile.TemporaryDirectory(prefix="benchwiz-package-") as temp:
        for command in COMMANDS:
            executable = binary_name(target, command)
            binary = Path(temp) / executable
            binary.write_bytes(contents[executable])
            binary.chmod(0o755)
            says = subprocess.check_output([str(binary), "--version"], text=True).strip()
            if says != f"{command} {version}":
                raise ValueError(f"Unexpected packaged binary version: {says!r}")
            help_text = subprocess.check_output([str(binary), "--help"], text=True)
            if "desktop" not in help_text or f"Usage: {command} " not in help_text:
                raise ValueError(f"Unexpected help from {executable}")


def open_desktop(binary):
    subprocess.run(["xvfb-run", "-a", "bash", "-euo", "pipefail", "-c", """
        "$1" desktop &
        child=$!
        trap "kill $child 2>/dev/null || true" EXIT
        timeout 20s xdotool search --sync --onlyvisible --name "^BenchWiz$"
        """, "_", str(binary)], check=True)


def check_install(archive, target, version, contents):
    executables = [binary_name(target, command) for command in COMMANDS]
    tag = "v" + version
    with tempfile.TemporaryDirectory(prefix="benchwiz-installer-") as temp:
        # Windows shortcuts expand 8.3 profile aliases such as RUNNER~1.
        work = Path(temp).resolve()
        downloads = work / "release files"
        downloads.mkdir()
        local_archive = downloads / archive.name
        shutil.copyfile(archive, local_archive)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        (downloads / "SHA256SUMS").write_text(f"{digest}  {archive.name}\n", encoding="ascii", newline="\n")
        env = os.environ | {
            "WIZ_RELEASE_URL": f"https://github.com/BatchRouter/BenchWiz/releases/download/{tag}",
            "WIZ_RELEASE_FILES": str(downloads),
        }
        if "-windows-" in target:
            profile = work / "user data"
            wrapper = work / "download.ps1"
            wrapper.write_text(POWERSHELL_DOWNLOAD, encoding="ascii")
            env.update({"LOCALAPPDATA": str(profile), "APPDATA": str(work / "roaming data"), "WIZ_INSTALLER": str(ROOT / "scripts/install.ps1"), "WIZ_TAG": tag})
            command = ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", str(wrapper)]
            installed = profile / "BenchWiz"
        else:
            stub = work / "curl"
            stub.write_text(SHELL_DOWNLOAD, encoding="ascii")
            stub.chmod(0o755)
            bin_dir = work / "user bin"
            env.update({"PATH": f"{work}{os.pathsep}{os.environ['PATH']}", "XDG_BIN_HOME": str(bin_dir)})
            command = ["sh", str(ROOT / "scripts/install.sh"), tag]
            installed = bin_dir

        subprocess.run(command, env=env, check=True)
        for name in executables:
            if (installed / name).read_bytes() != contents[name]:
                raise ValueError(f"Fresh installation did not install the verified {name}")
            (installed / name).write_bytes(b"old version")
        subprocess.run(command, env=env, check=True)
        for name in executables:
            if (installed / name).read_bytes() != contents[name]:
                raise ValueError(f"An upgrade did not replace the existing {name}")

        if "-linux-" in target:
            open_desktop(installed / "bwiz")

        local_archive.write_bytes(b"corrupt download")
        result = subprocess.run(command, env=env, capture_output=True, text=True)
        if result.returncode == 0 or f"Checksum mismatch for {archive.name}" not in result.stderr:
            raise ValueError(f"Expected a checksum failure, got {result.returncode} with {result.stderr!r}")
        for name in executables:
            if (installed / name).read_bytes() != contents[name]:
                raise ValueError(f"A failed upgrade changed the installed {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    current = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    packed = checked_contents(args.archive, args.target)
    check_commands(packed, args.target, current)
    check_install(args.archive, args.target, current, packed)
    # BuildWiz tests the code on Apple silicon only.
    if args.target == "x86_64-apple-darwin":
        subprocess.run(["cargo", "test", "--locked", "--release", "--target", args.target], cwd=ROOT, check=True)
