#!/usr/bin/env python3
"""Configures Tauri's generated iOS project for XMedia:
1. Enables NSAppTransportSecurity.NSAllowsLocalNetworking for loopback/LAN servers.
2. Enables UIBackgroundModes = [audio] so libmpv background music playback stays alive.
3. Optionally embeds prebuilt MPVKit .xcframework bundles into gen/apple/Frameworks
   and wires them into project.yml (regenerating the Xcode project via xcodegen).
"""

from __future__ import annotations

import argparse
import os
import pathlib
import plistlib
import shutil
import subprocess


def patch_info_plist(plist_path: pathlib.Path) -> None:
    with plist_path.open("rb") as f:
        data = plistlib.load(f)

    ats = data.get("NSAppTransportSecurity")
    if not isinstance(ats, dict):
        ats = {}
    ats["NSAllowsLocalNetworking"] = True
    data["NSAppTransportSecurity"] = ats

    bg_modes = data.get("UIBackgroundModes")
    if not isinstance(bg_modes, list):
        bg_modes = []
    if "audio" not in bg_modes:
        bg_modes.append("audio")
    data["UIBackgroundModes"] = bg_modes

    # Expose XMedia's Documents folder in iOS Files app and register "Open In" document types.
    data["UIFileSharingEnabled"] = True
    data["LSSupportsOpeningDocumentsInPlace"] = True
    doc_types = data.get("CFBundleDocumentTypes")
    if not isinstance(doc_types, list):
        doc_types = []
    if not any(isinstance(d, dict) and d.get("CFBundleTypeName") == "XMedia Media Files" for d in doc_types):
        doc_types.append(
            {
                "CFBundleTypeName": "XMedia Media Files",
                "LSHandlerRank": "Alternate",
                "LSItemContentTypes": [
                    "org.idpf.epub-container",
                    "com.adobe.pdf",
                    "public.plain-text",
                    "public.zip-archive",
                    "public.audio",
                    "public.movie",
                ],
            }
        )
    data["CFBundleDocumentTypes"] = doc_types

    with plist_path.open("wb") as f:
        plistlib.dump(data, f)

def collect_xcframeworks(src_dir: pathlib.Path) -> list[pathlib.Path]:
    if not src_dir.exists():
        return []
    if src_dir.is_dir() and src_dir.name.endswith(".xcframework"):
        return [src_dir]
    found: list[pathlib.Path] = []
    for item in sorted(src_dir.rglob("*.xcframework")):
        if item.is_dir():
            # Avoid nested xcframework matches if any
            if not any(parent.name.endswith(".xcframework") for parent in item.parents):
                found.append(item)
    return found


def patch_project_yml_with_frameworks(
    project_yml_path: pathlib.Path, rel_framework_paths: list[str]
) -> bool:
    if not project_yml_path.is_file() or not rel_framework_paths:
        return False

    text = project_yml_path.read_text(encoding="utf-8")
    marker_start = "# BEGIN XMEDIA LIBMPV FRAMEWORKS"
    marker_end = "# END XMEDIA LIBMPV FRAMEWORKS"
    if marker_start in text:
        before = text.split(marker_start)[0].rstrip()
        after = text.split(marker_end)[-1].lstrip("\n")
        text = f"{before}\n{after}"

    lines = text.splitlines()
    out: list[str] = []
    inserted = False
    in_ios_target = False

    for idx, line in enumerate(lines):
        out.append(line)
        stripped = line.strip()
        if stripped.endswith("_iOS:"):
            in_ios_target = True
        elif in_ios_target and not line.startswith(" ") and stripped:
            in_ios_target = False

        if in_ios_target and stripped == "dependencies:" and not inserted:
            indent = " " * (len(line) - len(line.lstrip()) + 2)
            out.append(f"{indent}{marker_start}")
            for rel in rel_framework_paths:
                out.append(f"{indent}- framework: {rel}")
                out.append(f"{indent}  embed: true")
                out.append(f"{indent}  codeSign: false")
            out.append(f"{indent}{marker_end}")
            inserted = True

    if not inserted:
        # Fallback: find the first `dependencies:` block anywhere in project.yml
        out = []
        for line in lines:
            out.append(line)
            if line.strip() == "dependencies:" and not inserted:
                indent = " " * (len(line) - len(line.lstrip()) + 2)
                out.append(f"{indent}{marker_start}")
                for rel in rel_framework_paths:
                    out.append(f"{indent}- framework: {rel}")
                    out.append(f"{indent}  embed: true")
                    out.append(f"{indent}  codeSign: false")
                out.append(f"{indent}{marker_end}")
                inserted = True

    if inserted:
        project_yml_path.write_text("\n".join(out) + "\n", encoding="utf-8")
    return inserted


def install_xcframeworks(apple_dir: pathlib.Path, mpv_dir: pathlib.Path | None) -> int:
    if mpv_dir is None or not mpv_dir.exists():
        return 0
    frameworks = collect_xcframeworks(mpv_dir)
    if not frameworks:
        return 0

    dst_root = apple_dir / "Frameworks"
    dst_root.mkdir(parents=True, exist_ok=True)
    rel_paths: list[str] = []
    for fw in frameworks:
        dst = dst_root / fw.name
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(fw, dst, symlinks=True)
        rel_paths.append(f"Frameworks/{fw.name}")

    project_yml = apple_dir / "project.yml"
    if patch_project_yml_with_frameworks(project_yml, rel_paths):
        xcodegen_bin = shutil.which("xcodegen")
        if xcodegen_bin:
            subprocess.run(
                [xcodegen_bin, "generate"],
                cwd=apple_dir,
                check=True,
            )
    return len(rel_paths)


def main() -> None:
    app_root = pathlib.Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(
        description="Configure XMedia iOS Info.plist and optional MPVKit Libmpv.xcframework"
    )
    parser.add_argument(
        "--apple-dir",
        type=pathlib.Path,
        default=app_root / "gen" / "apple",
    )
    parser.add_argument(
        "--mpv-xcframework",
        type=pathlib.Path,
        default=None,
        help="Path to Libmpv.xcframework or a directory containing MPVKit .xcframework bundles",
    )
    args = parser.parse_args()

    apple_dir: pathlib.Path = args.apple_dir
    if not apple_dir.is_dir():
        raise FileNotFoundError(f"iOS project directory not found: {apple_dir}")

    plists = sorted(apple_dir.glob("*/Info.plist"))
    if not plists:
        raise FileNotFoundError(f"No Info.plist found under {apple_dir}")
    for plist in plists:
        patch_info_plist(plist)

    mpv_dir = args.mpv_xcframework
    if mpv_dir is None:
        env_val = os.environ.get("XMEDIA_IOS_MPV_XCFRAMEWORK", "").strip()
        if env_val:
            mpv_dir = pathlib.Path(env_val)

    installed = install_xcframeworks(apple_dir, mpv_dir)
    if installed:
        print(f"Embedded {installed} iOS libmpv xcframework bundle(s) into {apple_dir / 'Frameworks'}")


if __name__ == "__main__":
    main()
