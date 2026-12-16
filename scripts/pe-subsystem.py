import struct, sys
paths = sys.argv[1:] or [r"release\aequalis.exe", r"release\aequalis-svc.exe"]
for path in paths:
    data = open(path, "rb").read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    assert data[pe:pe+4] == b"PE\0\0"
    magic = struct.unpack_from("<H", data, pe + 24)[0]
    subsystem = struct.unpack_from("<H", data, pe + 24 + 68)[0]
    print(path, "magic=0x%X" % magic, "subsystem=%d" % subsystem, "(2=GUI, 3=console)")
