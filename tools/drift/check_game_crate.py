#!/usr/bin/env python
"""Check that the game crate stays portable to the browser.

    py tools/drift/check_game_crate.py

Exits 1, naming each hit, if any file under crates/ksps-game/src contains
std::fs, std::thread, SystemTime, std::time::Instant, env::var or KSPS_
(comments and tests included: the game reads no environment, touches no file
system, starts no thread and reads no wall clock that panics on wasm; the
viewer fills its developer switches and writes its files). Exits 0 otherwise.
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
SRC = ROOT / "crates" / "ksps-game" / "src"
BANNED = ["std::fs", "std::thread", "SystemTime", "std::time::Instant", "env::var", "KSPS_"]


def hits(src=SRC):
    out = []
    for path in sorted(src.rglob("*")):
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for n, line in enumerate(text.splitlines(), 1):
            for word in BANNED:
                if word in line:
                    out.append(f"{path.relative_to(ROOT).as_posix()}:{n}: {word}: {line.strip()}")
    return out


def main():
    found = hits()
    for h in found:
        print(h)
    if found:
        print(f"{len(found)} hit(s): the game crate must not use {', '.join(BANNED)}")
        return 1
    print("game crate clean")
    return 0


if __name__ == "__main__":
    sys.exit(main())
