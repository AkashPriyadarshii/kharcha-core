#!/usr/bin/env python3
"""Fail if any ELF PT_LOAD segment has p_align < 16KB (0x4000).

Usage:
  python scripts/check_16kb_elf.py <file.so> [<file2.so> ...]
  python scripts/check_16kb_elf.py --dir <dir>   # scans **/lib*.so

Checks: every PT_LOAD segment p_align >= 16384 and p_offset % p_align == p_vaddr % p_align.
Exit 0 on pass, 1 on any failure.
"""
from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

PT_LOAD = 1
REQUIRED_ALIGN = 0x4000  # 16 KB


def parse_elf_loads(path: Path) -> list[dict]:
    data = path.read_bytes()
    if len(data) < 64 or data[:4] != b"\x7fELF":
        raise ValueError("not an ELF file")
    if data[4] != 2:
        raise ValueError("not ELF64 (only ELF64 supported)")
    # ELF64 header
    ei_data = data[5]  # 1=little, 2=big
    endian = "<" if ei_data == 1 else ">"
    e_phoff = struct.unpack_from(endian + "Q", data, 32)[0]
    e_phentsize = struct.unpack_from(endian + "H", data, 54)[0]
    e_phnum = struct.unpack_from(endian + "H", data, 56)[0]
    loads = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        if off + e_phentsize > len(data):
            raise ValueError(f"truncated program header {i}")
        # Elf64_Phdr: p_type,u32 p_flags,u32 p_offset,u64 p_vaddr,u64 p_paddr,u64 p_filesz,u64 p_memsz,u64 p_align,u64
        p_type, p_flags, p_offset, p_vaddr, p_paddr, p_filesz, p_memsz, p_align = struct.unpack_from(
            endian + "IIQQQQQQ", data, off
        )
        if p_type == PT_LOAD:
            loads.append(
                {
                    "index": i,
                    "p_offset": p_offset,
                    "p_vaddr": p_vaddr,
                    "p_filesz": p_filesz,
                    "p_memsz": p_memsz,
                    "p_align": p_align,
                    "p_flags": p_flags,
                }
            )
    return loads


def check_file(path: Path) -> list[str]:
    errors: list[str] = []
    try:
        loads = parse_elf_loads(path)
    except Exception as e:  # noqa: BLE001 - surface parse errors as failures
        return [f"{path}: ERROR reading ELF: {e}"]
    if not loads:
        return [f"{path}: ERROR no PT_LOAD segments found"]
    for seg in loads:
        align = seg["p_align"]
        if align < REQUIRED_ALIGN:
            errors.append(
                f"{path}: LOAD ph[{seg['index']}] p_align=0x{align:x} ({align}) < 0x{REQUIRED_ALIGN:x} ({REQUIRED_ALIGN})"
            )
        # Congruence check (Android 16KB loader requirement)
        if align > 0 and (seg["p_offset"] % align) != (seg["p_vaddr"] % align):
            errors.append(
                f"{path}: LOAD ph[{seg['index']}] p_offset%p_align (0x{seg['p_offset'] % align:x}) != p_vaddr%p_align (0x{seg['p_vaddr'] % align:x})"
            )
    if not errors:
        aligns = ", ".join(f"ph[{s['index']}]=0x{s['p_align']:x}" for s in loads)
        print(f"PASS {path} ({len(loads)} PT_LOAD segments; {aligns})")
    return errors


def collect_from_dir(root: Path) -> list[Path]:
    files = sorted(p for p in root.rglob("*.so") if p.is_file())
    return files


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("files", nargs="*", help=".so files to check")
    ap.add_argument("--dir", action="append", default=[], help="directory to scan for *.so (recursive)")
    args = ap.parse_args(argv)

    targets: list[Path] = [Path(f) for f in args.files]
    for d in args.dir:
        targets.extend(collect_from_dir(Path(d)))

    # de-dupe while preserving order
    seen: set[Path] = set()
    uniq: list[Path] = []
    for t in targets:
        r = t.resolve()
        if r not in seen:
            seen.add(r)
            uniq.append(t)
    targets = uniq

    if not targets:
        print("ERROR: no .so files given (pass files or --dir)", file=sys.stderr)
        return 2

    all_errors: list[str] = []
    for path in targets:
        if not path.exists():
            all_errors.append(f"{path}: ERROR file not found")
            continue
        all_errors.extend(check_file(path))

    if all_errors:
        for e in all_errors:
            print(f"FAIL {e}", file=sys.stderr)
        print(f"\nFAILED: {len(all_errors)} issue(s) across {len(targets)} file(s)", file=sys.stderr)
        return 1

    print(f"\nOK: {len(targets)} file(s) passed 16KB PT_LOAD alignment check")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
