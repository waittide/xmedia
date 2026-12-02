#!/usr/bin/env python3
"""Fetches and stages prebuilt LGPL libmpv runtime libraries for XMedia Tauri bundles.

Supported platforms:
- android-aarch64 : Extracts arm64-v8a libmpv.so + FFmpeg .so from Maven Central AAR
- windows-x86_64  : Extracts libmpv-2.dll from prebuilt LGPL mpv-dev archive (via 7z)
- macos-aarch64   : Stages Libmpv.xcframework (MPVKit) or local Homebrew libmpv.2.dylib
- macos-x86_64    : Stages Libmpv.xcframework (MPVKit) or local Homebrew libmpv.2.dylib
- ios-aarch64     : Extracts MPVKit Libmpv.xcframework (+ companion xcframeworks)
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
import zipfile

USER_AGENT = "XMedia-Build/1.0"

DEFAULT_ANDROID_AAR_URLS = [
    # Maven Central LGPL prebuilt libmpv Android AAR (arm64-v8a)
    "https://repo1.maven.org/maven2/dev/jdtech/mpv/libmpv/0.4.2/libmpv-0.4.2.aar",
    "https://repo1.maven.org/maven2/io/github/abdallahmehiz/mpv-android-lib/0.1.9/mpv-android-lib-0.1.9.aar",
]

DEFAULT_MPVKIT_GITHUB_API = "https://api.github.com/repos/mpvkit/MPVKit/releases/latest"
DEFAULT_WIN_GITHUB_API = "https://api.github.com/repos/zhongfly/mpv-winbuild/releases/latest"


def http_get_bytes(url: str, timeout: int = 60) -> bytes:
    headers = {"User-Agent": USER_AGENT}
    gh_token = os.environ.get("GITHUB_TOKEN", "").strip()
    if gh_token and "api.github.com" in url:
        headers["Authorization"] = f"Bearer {gh_token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def download_file(url: str, dst: pathlib.Path, timeout: int = 180) -> None:
    headers = {"User-Agent": USER_AGENT}
    gh_token = os.environ.get("GITHUB_TOKEN", "").strip()
    if gh_token and ("api.github.com" in url or "github.com" in url):
        headers["Authorization"] = f"Bearer {gh_token}"
    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=timeout) as resp, dst.open("wb") as out:
        shutil.copyfileobj(resp, out)


def fetch_android_aarch64(out_dir: pathlib.Path) -> list[pathlib.Path]:
    existing = sorted(out_dir.glob("*.so"))
    if any(p.name == "libmpv.so" for p in existing):
        print(f"Using cached Android libmpv libraries in {out_dir}")
        return existing

    urls: list[str] = []
    override = os.environ.get("XMEDIA_MPV_ANDROID_AAR_URL", "").strip()
    if override:
        urls.append(override)
    urls.extend(DEFAULT_ANDROID_AAR_URLS)

    last_err: Exception | None = None
    out_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        aar_path = pathlib.Path(tmp) / "libmpv.aar"
        for url in urls:
            try:
                print(f"Downloading Android libmpv AAR from {url}")
                download_file(url, aar_path)
                extracted: list[pathlib.Path] = []
                with zipfile.ZipFile(aar_path, "r") as zf:
                    for member in zf.namelist():
                        if member.startswith("jni/arm64-v8a/") and member.endswith(".so"):
                            name = pathlib.Path(member).name
                            dst = out_dir / name
                            with zf.open(member) as src, dst.open("wb") as fout:
                                shutil.copyfileobj(src, fout)
                            extracted.append(dst)
                if any(p.name == "libmpv.so" for p in extracted):
                    print(f"Extracted {len(extracted)} Android arm64-v8a .so files")
                    return extracted
            except Exception as err:
                last_err = err
                print(f"Android AAR fetch attempt failed ({url}): {err}", file=sys.stderr)

    raise RuntimeError(f"Unable to fetch Android libmpv.so: {last_err}")


def fetch_windows_x86_64(out_dir: pathlib.Path) -> list[pathlib.Path]:
    cached = out_dir / "libmpv-2.dll"
    if cached.is_file():
        print(f"Using cached Windows {cached}")
        return [cached]

    out_dir.mkdir(parents=True, exist_ok=True)
    asset_url = os.environ.get("XMEDIA_MPV_WIN_URL", "").strip()
    if not asset_url:
        release = json.loads(http_get_bytes(DEFAULT_WIN_GITHUB_API).decode("utf-8"))
        assets = release.get("assets", [])
        # Prefer LGPL x86_64 dev package containing libmpv-2.dll
        candidates = [
            a
            for a in assets
            if isinstance(a.get("name"), str)
            and "mpv-dev" in a["name"].lower()
            and "x86_64" in a["name"].lower()
            and "v3" not in a["name"].lower()
            and a["name"].lower().endswith((".7z", ".zip"))
        ]
        lgpl = [a for a in candidates if "lgpl" in a["name"].lower()]
        chosen = (lgpl or candidates or [None])[0]
        if not chosen:
            raise RuntimeError("No matching Windows x86_64 mpv-dev asset found in latest release")
        asset_url = chosen["browser_download_url"]

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = pathlib.Path(tmp)
        ext = ".zip" if asset_url.lower().endswith(".zip") else ".7z"
        archive_path = tmp_dir / f"mpv-win{ext}"
        extract_dir = tmp_dir / "extracted"
        extract_dir.mkdir()
        print(f"Downloading Windows libmpv archive from {asset_url}")
        download_file(asset_url, archive_path)

        if ext == ".zip":
            with zipfile.ZipFile(archive_path, "r") as zf:
                zf.extractall(extract_dir)
        else:
            seven_z = shutil.which("7z") or shutil.which("7za") or shutil.which("7zz")
            if not seven_z:
                raise RuntimeError("7z executable not found to extract Windows libmpv .7z archive")
            subprocess.run(
                [seven_z, "x", "-y", f"-o{extract_dir}", str(archive_path)],
                check=True,
                stdout=subprocess.DEVNULL,
            )

        dll = next(
            (
                p
                for p in extract_dir.rglob("*.dll")
                if p.name.lower() in {"libmpv-2.dll", "mpv-2.dll"}
            ),
            None,
        )
        if dll is None:
            raise RuntimeError("libmpv-2.dll not found inside downloaded Windows archive")
        shutil.copyfile(dll, cached)
        print(f"Staged Windows {cached} ({cached.stat().st_size} bytes)")
        return [cached]


def fetch_mpvkit_xcframework(out_dir: pathlib.Path, asset_preference: list[str]) -> list[pathlib.Path]:
    existing = sorted(p for p in out_dir.glob("*.xcframework") if p.is_dir())
    if existing:
        print(f"Using cached xcframework bundle(s) in {out_dir}")
        return existing

    out_dir.mkdir(parents=True, exist_ok=True)
    asset_url = os.environ.get("XMEDIA_MPV_IOS_URL", "").strip()
    if not asset_url:
        release = json.loads(http_get_bytes(DEFAULT_MPVKIT_GITHUB_API).decode("utf-8"))
        assets = release.get("assets", [])
        chosen = None
        for pref in asset_preference:
            for a in assets:
                name = str(a.get("name", "")).lower()
                if pref in name and name.endswith(".zip"):
                    chosen = a
                    break
            if chosen:
                break
        if not chosen:
            raise RuntimeError("No matching MPVKit xcframework zip asset found in latest release")
        asset_url = chosen["browser_download_url"]

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = pathlib.Path(tmp)
        zip_path = tmp_dir / "mpvkit.zip"
        extract_dir = tmp_dir / "extracted"
        extract_dir.mkdir()
        print(f"Downloading MPVKit xcframework archive from {asset_url}")
        download_file(asset_url, zip_path)
        subprocess.run(["unzip", "-qo", str(zip_path), "-d", str(extract_dir)], check=True)

        copied: list[pathlib.Path] = []
        for xcfw in sorted(extract_dir.rglob("*.xcframework")):
            if not xcfw.is_dir():
                continue
            if any(p.name.endswith(".xcframework") for p in xcfw.parents):
                continue
            dst = out_dir / xcfw.name
            if dst.exists():
                shutil.rmtree(dst)
            shutil.copytree(xcfw, dst, symlinks=True)
            copied.append(dst)
        if not copied:
            raise RuntimeError("No .xcframework bundles found inside MPVKit archive")
        print(f"Staged {len(copied)} xcframework bundle(s) in {out_dir}")
        return copied


def fetch_macos_libmpv(out_dir: pathlib.Path, arch: str) -> list[pathlib.Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    # Prefer MPVKit Libmpv.xcframework macOS slice (self-contained LGPL framework)
    try:
        xcfws = fetch_mpvkit_xcframework(out_dir / "_xcfw", ["libmpv-lgpl", "libmpv.xcframework"])
        staged: list[pathlib.Path] = []
        for xcfw in xcfws:
            for mac_slice in sorted(xcfw.glob("macos-*")):
                for fw in sorted(mac_slice.glob("*.framework")):
                    dst = out_dir / fw.name
                    if dst.exists():
                        shutil.rmtree(dst)
                    shutil.copytree(fw, dst, symlinks=True)
                    staged.append(dst)
        if staged:
            print(f"Staged {len(staged)} macOS framework(s) for {arch}")
            return staged
    except Exception as err:
        print(f"MPVKit macOS slice unavailable ({err}); checking Homebrew libmpv", file=sys.stderr)

    # Fallback: copy local Homebrew libmpv.2.dylib if installed
    for candidate in [
        pathlib.Path("/opt/homebrew/lib/libmpv.2.dylib"),
        pathlib.Path("/usr/local/lib/libmpv.2.dylib"),
    ]:
        if candidate.is_file():
            dst = out_dir / "libmpv.2.dylib"
            shutil.copyfile(candidate, dst)
            print(f"Staged Homebrew {dst}")
            return [dst]

    raise RuntimeError(f"Unable to locate or fetch macOS libmpv for {arch}")


def patch_tauri_conf(conf_path: pathlib.Path, platform: str, out_dir: pathlib.Path) -> None:
    data = json.loads(conf_path.read_text(encoding="utf-8"))
    bundle = data.setdefault("bundle", {})
    rel_base = os.path.relpath(out_dir.resolve(), conf_path.parent.resolve()).replace("\\", "/")

    if platform == "windows-x86_64":
        dll = out_dir / "libmpv-2.dll"
        if dll.is_file():
            resources = bundle.get("resources")
            if not isinstance(resources, dict):
                resources = {}
            resources[f"{rel_base}/libmpv-2.dll"] = "libmpv-2.dll"
            bundle["resources"] = resources
            conf_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
            print(f"Registered {rel_base}/libmpv-2.dll in {conf_path}")
    elif platform.startswith("macos-"):
        mac_cfg = bundle.setdefault("macOS", {})
        frameworks = mac_cfg.get("frameworks")
        if not isinstance(frameworks, list):
            frameworks = []
        added = 0
        for item in sorted(out_dir.iterdir()):
            if item.name.endswith(".framework") or item.name.endswith(".dylib"):
                entry = f"{rel_base}/{item.name}"
                if entry not in frameworks:
                    frameworks.append(entry)
                    added += 1
        if added:
            mac_cfg["frameworks"] = frameworks
            conf_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
            print(f"Registered {added} macOS libmpv framework(s) in {conf_path}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Fetch prebuilt LGPL libmpv binaries for XMedia")
    parser.add_argument(
        "--platform",
        required=True,
        choices=[
            "android-aarch64",
            "windows-x86_64",
            "macos-aarch64",
            "macos-x86_64",
            "ios-aarch64",
        ],
    )
    parser.add_argument("--out", type=pathlib.Path, required=True)
    parser.add_argument("--patch-tauri-conf", type=pathlib.Path, default=None)
    parser.add_argument(
        "--optional",
        action="store_true",
        help="Do not fail the build if upstream mirror is temporarily unreachable",
    )
    args = parser.parse_args()

    try:
        if args.platform == "android-aarch64":
            fetch_android_aarch64(args.out)
        elif args.platform == "windows-x86_64":
            fetch_windows_x86_64(args.out)
        elif args.platform == "ios-aarch64":
            fetch_mpvkit_xcframework(args.out, ["libmpv-lgpl", "libmpv.xcframework"])
        elif args.platform in {"macos-aarch64", "macos-x86_64"}:
            fetch_macos_libmpv(args.out, args.platform)

        if args.patch_tauri_conf is not None and args.patch_tauri_conf.is_file():
            patch_tauri_conf(args.patch_tauri_conf, args.platform, args.out)
    except Exception as err:
        if args.optional:
            print(
                f"::warning::Optional prebuilt libmpv fetch failed for {args.platform}: {err}",
                file=sys.stderr,
            )
            return
        raise


if __name__ == "__main__":
    main()
