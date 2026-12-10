"""Run with python3 -B -m unittest discover -s scripts."""
import hashlib
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

from check_16kb_elf import parse_elf_loads


SCRIPTS = Path(__file__).resolve().parent


def elf64(*headers: tuple[int, int, int, int]) -> bytes:
    """Build a little-endian ELF header and its program header table."""
    ident = b"\x7fELF\x02\x01\x01".ljust(16, b"\0")
    header = struct.pack("<16sHHIQQQIHHHHHH", ident, 3, 183, 1, 0, 64, 0,
                         0, 64, 56, len(headers), 0, 0, 0)
    return header + b"".join(
        struct.pack("<IIQQQQQQ", kind, 5, offset, vaddr, 0, 0, 0, align)
        for kind, offset, vaddr, align in headers
    )


class ValidatorTests(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def run_script(self, script: str, *args: str | Path) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPTS / script), *map(str, args)],
            cwd=self.root, capture_output=True, text=True, timeout=10,
        )

    def check_elf(self, path: Path) -> subprocess.CompletedProcess[str]:
        return self.run_script("check_16kb_elf.py", path)

    def test_aligned_loads(self) -> None:
        path = self.root / "libaligned.so"
        path.write_bytes(elf64((4, 0, 0, 4), (1, 0x120, 0x4120, 0x4000),
                               (1, 0x200, 0x8200, 0x8000)))
        loads = parse_elf_loads(path)
        self.assertEqual(
            [(s["index"], s["p_offset"], s["p_vaddr"], s["p_align"]) for s in loads],
            [(1, 0x120, 0x4120, 0x4000), (2, 0x200, 0x8200, 0x8000)],
        )
        result = self.check_elf(path)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"PASS {path} (2 PT_LOAD segments; ph[1]=0x4000, ph[2]=0x8000)",
                      result.stdout)
        self.assertEqual(result.stderr, "")

    def assert_elf_failure(self, path: Path, diagnostic: str) -> None:
        result = self.check_elf(path)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(f"FAIL {path}: {diagnostic}", result.stderr)
        self.assertIn("FAILED: 1 issue(s) across 1 file(s)", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_misaligned_loads(self) -> None:
        for header, diagnostic in [
            ((1, 0x120, 0x4120, 0x1000), "p_align=0x1000 (4096) < 0x4000 (16384)"),
            ((1, 0x120, 0x4200, 0x4000), "p_offset%p_align (0x120) != p_vaddr%p_align (0x200)"),
        ]:
            with self.subTest(header=header):
                path = self.root / "libmisaligned.so"
                path.write_bytes(elf64(header))
                self.assert_elf_failure(path, f"LOAD ph[0] {diagnostic}")

    def test_missing_elf(self) -> None:
        path = self.root / "libmissing.so"
        with self.assertRaises(FileNotFoundError):
            parse_elf_loads(path)
        self.assert_elf_failure(path, "ERROR file not found")

    def test_malformed_elf(self) -> None:
        for data, diagnostic in [
            (bytes(64), "not an ELF file"),
            (elf64((1, 0, 0, 0x4000))[:-1], "truncated program header 0"),
        ]:
            with self.subTest(diagnostic=diagnostic):
                path = self.root / "libmalformed.so"
                path.write_bytes(data)
                with self.assertRaisesRegex(ValueError, diagnostic):
                    parse_elf_loads(path)
                self.assert_elf_failure(path, f"ERROR reading ELF: {diagnostic}")

    def test_so_sync_hashes(self) -> None:
        core = self.root / "core" / "arm64-v8a" / "libkharcha_core.so"
        app = self.root / "app" / "arm64-v8a" / core.name
        payload = b"core fixture"
        core_hash = hashlib.sha256(payload).hexdigest()
        for path in (core, app):
            path.parent.mkdir(parents=True)
            path.write_bytes(payload)

        args = ("verify_so_sync.py", "--core-jni", self.root / "core",
                "--app-jni", self.root / "app", "--abis", "arm64-v8a")
        result = self.run_script(*args)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"OK   arm64-v8a  sha256={core_hash}  size={len(payload)}", result.stdout)
        self.assertIn("OK: 1 ABI(s) in sync", result.stdout)
        self.assertEqual(result.stderr, "")

        other = b"diff fixture"
        app.write_bytes(other)
        app_hash = hashlib.sha256(other).hexdigest()
        result = self.run_script(*args)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(f"FAIL MISMATCH arm64-v8a:\n  core: {core_hash}  ({core})"
                      f"\n  app:  {app_hash}  ({app})", result.stderr)
        self.assertEqual(result.stdout, "")


if __name__ == "__main__":
    unittest.main()
