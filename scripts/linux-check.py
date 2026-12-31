"""Says whether the Linux program can be given away: build-linux.ps1 runs this on what it built.

    python -I linux-check.py <program> <user name> <folder of this computer>...

It stops when the program needs a library besides those of glibc, a glibc after 2.28 or something no
library gives, when it offers its own copies of libraries to the ones it opens, or when a folder or
the user of this computer is named in it.
"""

import re
import struct
import sys
from pathlib import Path

GLIBC = re.compile(r"lib(c|m|dl|pthread|rt|util)\.so\.\d+|ld-linux-x86-64\.so\.2")
NEWEST = (2, 28)


def text(table, at):
    return table[at:table.index(b"\0", at)].decode()


def sections(program):
    """The named parts of a 64-bit ELF file: name -> (address of its bytes, bytes)."""
    if program[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<H", program, 18)[0] != 62:
        sys.exit("this is not a program for 64-bit Linux on Intel and AMD")
    start, = struct.unpack_from("<Q", program, 40)
    size, count, names = struct.unpack_from("<HHH", program, 58)
    headers = [struct.unpack_from("<IIQQQQ", program, start + size * i) for i in range(count)]
    table = program[headers[names][4]:][:headers[names][5]]
    # A part of kind 8 takes no place in the file.
    return {text(table, name): b"" if kind == 8 else program[offset:offset + length]
            for name, kind, _, _, offset, length in headers}


def versions(needs, strings):
    """What the program asks of each library: number of the version -> (library, version)."""
    found, at = {}, 0
    while needs:
        _, count, library, first, following = struct.unpack_from("<HHIII", needs, at)
        entry = at + first
        for _ in range(count):
            _, _, number, name, step = struct.unpack_from("<IHHII", needs, entry)
            found[number] = (text(strings, library), text(strings, name))
            entry += step
        if following == 0:
            break
        at += following
    return found


def problems(program, user, folders):
    parts = sections(program)
    strings = parts[".dynstr"]

    needed = []
    for tag, value in struct.iter_unpack("<QQ", parts[".dynamic"]):
        if tag == 1:
            needed.append(text(strings, value))
        elif tag in (15, 29):
            yield f"it searches libraries in {text(strings, value)}"
    print("needs", " ".join(needed))
    for library in needed:
        if not GLIBC.fullmatch(library):
            yield f"{library} is not inside the program"
    if parts.get(".interp") != b"/lib64/ld-linux-x86-64.so.2\0":
        yield f"it is started by {parts.get('.interp')}"

    asked = versions(parts.get(".gnu.version_r", b""), strings)
    newest = (0,)
    for library, name in asked.values():
        number = re.fullmatch(r"GLIBC_(\d+(?:\.\d+)+)", name)
        if not number:
            yield f"it needs {name} of {library}"
            continue
        number = tuple(map(int, number[1].split(".")))
        newest = max(newest, number)
        if number > NEWEST:
            yield f"it needs {name} of {library}"
    print("needs glibc", ".".join(map(str, newest)), "or later")

    numbers = struct.iter_unpack("<H", parts[".gnu.version"])
    symbols = struct.iter_unpack("<IBBHQQ", parts[".dynsym"])
    for (name, info, _, section, _, _), (number,) in zip(symbols, numbers, strict=True):
        weak = info >> 4 == 2
        if section == 0 and name and not weak and number & 0x7FFF not in asked:
            yield f"nothing gives {text(strings, name)}"
        # The graphics driver has an expat too. It must not find the one of the program.
        if section != 0 and re.match(r"XML_|Fc[A-Z]|FT_|xcb_|xkb_|_Unwind", text(strings, name)):
            yield f"it offers {text(strings, name)} to the libraries it opens"

    private = [rb"[a-z]:[\\/]+users[\\/]", rb"[\\/]" + re.escape(user.encode()) + rb"(?![a-z0-9_-])"]
    for folder in map(Path, folders):
        private.append(rb"[\\/]+".join(re.escape(part.strip("\\/").encode()) for part in folder.parts))
    for named in {found[0] for one in private for found in re.finditer(one, program, re.IGNORECASE)}:
        at = program.index(named)
        around = re.split(rb"[^\x20-\x7e]", program[at:at + 120])[0]
        yield f"it names a folder of this computer: {around.decode()}"


def main():
    program = Path(sys.argv[1]).read_bytes()
    found = list(problems(program, sys.argv[2], sys.argv[3:]))
    for problem in found:
        print(f"PROBLEM: {problem}")
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
