"""Snapshot file: one record per game frame (inputs plus raw rider memory).

Layout is documented in SNAPSHOT.md. Little-endian throughout.
"""
import json
import struct
from collections import namedtuple

MAGIC = b"KSPSNAP1"
NO_RIDER = 1
DEMO = 2
PAUSED = 4
WRITTEN = 8

_FIXED = struct.Struct("<IffIffI")

Record = namedtuple(
    "Record",
    "frame clock dt flags stick_x stick_y buttons regions",
)


class Writer:
    def __init__(self, path, header):
        self.header = header
        self.sizes = [r["size"] for r in header["regions"]]
        self.f = open(path, "wb")
        blob = json.dumps(header).encode("utf-8")
        self.f.write(MAGIC + struct.pack("<I", len(blob)) + blob)

    def write(self, frame, clock, dt, flags, stick_x, stick_y, buttons, regions=None):
        self.f.write(_FIXED.pack(frame, clock, dt, flags, stick_x, stick_y, buttons))
        if flags & NO_RIDER:
            return
        if regions is None or len(regions) != len(self.sizes):
            raise ValueError("region list does not match header")
        for blob, size in zip(regions, self.sizes):
            if len(blob) != size:
                raise ValueError("region size does not match header")
            self.f.write(blob)

    def flush(self):
        """Push buffered records to the file, so a reader sees them whole."""
        self.f.flush()

    def close(self):
        self.f.close()


def read(path):
    """Return (header, iterator of Record). A trailing partial record is ignored."""
    with open(path, "rb") as f:
        data = f.read()
    if data[:8] != MAGIC:
        raise ValueError("not a snapshot file (bad magic)")
    (hlen,) = struct.unpack_from("<I", data, 8)
    header = json.loads(data[12:12 + hlen].decode("utf-8"))
    return header, _records(data, 12 + hlen, header["regions"])


def _records(data, pos, regions):
    total = sum(r["size"] for r in regions)
    while pos + _FIXED.size <= len(data):
        frame, clock, dt, flags, sx, sy, buttons = _FIXED.unpack_from(data, pos)
        need = _FIXED.size + (0 if flags & NO_RIDER else total)
        if pos + need > len(data):
            return
        p = pos + _FIXED.size
        out = {}
        if not flags & NO_RIDER:
            for r in regions:
                out[r["name"]] = data[p:p + r["size"]]
                p += r["size"]
        yield Record(frame, clock, dt, flags, sx, sy, buttons, out)
        pos += need
