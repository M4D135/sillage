"""Tables des deux services de test, TSID 1 et PID 4096 et 4097."""

def crc_mpeg(data):
    crc = 0xffffffff
    for b in data:
        crc ^= b << 24
        for _ in range(8):
            crc = (crc << 1 ^ (0x04c11db7 if crc >> 31 else 0)) & 0xffffffff
    return crc.to_bytes(4, "big")


def pat(programs, version):
    routes = {101: bytes.fromhex("00 65 f0 00"), 202: bytes.fromhex("00 ca f0 01")}
    entries = b"".join(routes[n] for n in programs)
    header = bytes([0, 0xb0, 9 + len(entries), 0, 1, 0xc1 | (version << 1), 0, 0])
    body = header + entries
    return (body + crc_mpeg(body)).ljust(183, b"\xff")
