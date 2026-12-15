#!/usr/bin/env python
"""Check that the game crate stays portable to the browser.

    py tools/drift/check_game_crate.py

Exits 1, naming each hit, if any file under crates/ksps-game/src (comments
and tests included) uses the file system, threads, processes, the network,
the environment or a wall clock that panics on wasm: std::fs, std::thread,
std::process, std::net, std::env, SystemTime, std::time::Instant, env::var,
KSPS_; grouped imports count too (`use std::{fs, thread}`,
`use std::time::{Duration, Instant}`). The game reads no environment and
touches no file system; the viewer fills its developer switches and writes its
files. Exits 0 otherwise.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
SRC = ROOT / "crates" / "ksps-game" / "src"
BANNED = ["std::fs", "std::thread", "std::process", "std::net", "std::env", "SystemTime",
          "std::time::Instant", "env::var", "KSPS_"]
# Modules banned when named inside a `std::{...}` group (braces may nest
# one level and span lines).
MODULES = r"(?:fs|thread|process|net|env)"
GROUP = r"\{(?:[^{}]|\{[^{}]*\})*\}"
PATTERNS = [
    # use std::{fs, ...}; use std::{io, thread::spawn}
    re.compile(r"\bstd::" + r"\{(?:[^{}]|\{[^{}]*\})*?\b" + MODULES + r"\b(?:[^{}]|\{[^{}]*\})*\}"),
    # use std::time::{Duration, Instant}
    re.compile(r"\bstd::time::\{[^{}]*\bInstant\b[^{}]*\}"),
    # use std::{time::Instant, ...}; use std::{time::{Duration, Instant}}
    re.compile(r"\bstd::\{(?:[^{}]|\{[^{}]*\})*?\btime::(?:Instant\b|\{[^{}]*\bInstant\b)"),
]


def hits(src=SRC):
    out = []
    for path in sorted(src.rglob("*")):
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        rel = path.relative_to(ROOT).as_posix()
        for n, line in enumerate(text.splitlines(), 1):
            for word in BANNED:
                if word in line:
                    out.append(f"{rel}:{n}: {word}: {line.strip()}")
        for pat in PATTERNS:
            for m in pat.finditer(text):
                n = text.count("\n", 0, m.start()) + 1
                out.append(f"{rel}:{n}: grouped import: {' '.join(m.group(0).split())}")
    return out


def self_test():
    """The grouped forms are caught; harmless ones are not."""
    bad = ["use std::{fs, io};", "use std::{io, thread::spawn};", "use std::time::{Duration, Instant};",
           "use std::{time::Instant, io};", "use std::{time::{Duration, Instant}};",
           "use std::{\n    collections::HashMap,\n    process,\n};", "use std::{net::TcpStream};",
           "use std::{env};"]
    good = ["use std::time::Duration;", "use std::{collections::HashMap, sync::Arc};",
            "use bevy::platform::time::{Duration, Instant};", "use std::{io, time::{Duration}};"]
    for s in bad:
        assert any(p.search(s) for p in PATTERNS), s
    for s in good:
        assert not any(p.search(s) for p in PATTERNS), s


def main():
    self_test()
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
