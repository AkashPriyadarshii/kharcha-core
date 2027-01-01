#!/usr/bin/env python3
"""Verify libkharcha_core.so files (and optionally Kotlin bindings) are in sync.

Compares SHA256 of matching ABI files:
  <core>/target/jniLibs/<abi>/libkharcha_core.so
  <app>/.../jniLibs/<abi>/libkharcha_core.so

Optional binding pair (--core-bindings / --app-bindings) compares the generated
Kotlin file too. The UniFFI runtime checksum catches shape drift at app start,
but a hash mismatch here catches a stale .kt before shipping.

Exit 0 if all present ABIs (and bindings, when given) match. Exit 1 on
mismatch/missing.
"""
from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path

DEFAULT_ABIS = ["arm64-v8a", "x86_64"]
SO_NAME = "libkharcha_core.so"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--core-jni", required=True, help="core jniLibs root (contains <abi>/libkharcha_core.so)")
    ap.add_argument("--app-jni", required=True, help="app jniLibs root (contains <abi>/libkharcha_core.so)")
    ap.add_argument("--abis", default=",".join(DEFAULT_ABIS), help="comma-separated ABIs to check")
    ap.add_argument("--core-bindings", help="core generated kharcha_core.kt path (optional)")
    ap.add_argument("--app-bindings", help="app embedded kharcha_core.kt path (optional)")
    args = ap.parse_args(argv)

    core_root = Path(args.core_jni)
    app_root = Path(args.app_jni)
    abis = [a.strip() for a in args.abis.split(",") if a.strip()]

    errors: list[str] = []
    ok_lines: list[str] = []
    checked = 0
    for abi in abis:
        core_so = core_root / abi / SO_NAME
        app_so = app_root / abi / SO_NAME
        if not core_so.exists():
            errors.append(f"MISSING core: {core_so}")
            continue
        if not app_so.exists():
            errors.append(f"MISSING app:  {app_so}")
            continue
        core_hash = sha256(core_so)
        app_hash = sha256(app_so)
        checked += 1
        if core_hash != app_hash:
            errors.append(
                f"MISMATCH {abi}:\n  core: {core_hash}  ({core_so})\n  app:  {app_hash}  ({app_so})"
            )
        else:
            size = core_so.stat().st_size
            ok_lines.append(f"OK   {abi}  sha256={core_hash}  size={size}")

    if bool(args.core_bindings) != bool(args.app_bindings):
        errors.append("BINDINGS: pass both --core-bindings and --app-bindings or neither")
    elif args.core_bindings and args.app_bindings:
        core_kt = Path(args.core_bindings)
        app_kt = Path(args.app_bindings)
        if not core_kt.exists():
            errors.append(f"MISSING core bindings: {core_kt}")
        elif not app_kt.exists():
            errors.append(f"MISSING app bindings:  {app_kt}")
        else:
            cb, ab = sha256(core_kt), sha256(app_kt)
            if cb != ab:
                errors.append(
                    f"BINDINGS MISMATCH:\n  core: {cb}  ({core_kt})\n  app:  {ab}  ({app_kt})"
                )
            else:
                ok_lines.append(f"OK   bindings  sha256={cb}  size={core_kt.stat().st_size}")

    if errors:
        for line in ok_lines:
            print(line)
        for e in errors:
            print(f"FAIL {e}", file=sys.stderr)
        print(f"\nFAILED: {len(errors)} issue(s), {checked} ABI(s) matched", file=sys.stderr)
        return 1

    for line in ok_lines:
        print(line)

    if checked == 0:
        print("ERROR: no ABIs checked", file=sys.stderr)
        return 2

    print(f"\nOK: {checked} ABI(s) in sync")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
