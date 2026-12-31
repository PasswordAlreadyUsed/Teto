"""Gets the tools of the Linux build, and compiles the C libraries that go inside the program.

build-linux.ps1 runs this file; it is not meant to be run alone:

    python -I linux-libraries.py <tools folder> download    get what is missing (about 110 MB)
    python -I linux-libraries.py <tools folder> build       compile the libraries, if they are old

The libraries come from their official sources, with a pinned version and checksum. Their own build
systems (autoconf, meson) do not run on Windows, so the few files that matter are compiled here, with
the settings those systems choose for a Linux of 2018. They look for fonts, keyboards and settings
where Linux keeps them (/etc, /usr/share), never in a folder of this computer.

libxcb is the exception: linux-xcb.c says why the program opens the one of the computer.
"""

import hashlib
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
JOBS = 4

# name: (address, SHA-256)
TOOLS = {
    "zig": (
        "https://ziglang.org/download/0.17.1/zig-x86_64-windows-0.17.1.zip",
        "b03f477a1943673e02aca0f570e8030dffd536ce1f45cbc4d3326ec31159562e",
    ),
    # Only its bison is used, for the keyboard library's parser.
    "bison": (
        "https://github.com/lexxmark/winflexbison/releases/download/v2.5.26/win_flex_bison-2.5.26.zip",
        "d6b348e63ef2a1101298ace92f70db4ce917af9ac85afd4e822bea9aa7f9e18a",
    ),
}
SOURCES = {
    "expat": (
        "https://github.com/libexpat/libexpat/releases/download/R_2_11_0/expat-2.11.0.tar.xz",
        "61e7614b602201c28a189dafee78f5bceaee192bbde46a930752ff09cf5542fa",
    ),
    "freetype": (
        "https://download.savannah.gnu.org/releases/freetype/freetype-2.15.0.tar.gz",
        "9186627467a616d9a9e3e574748ac0c45fa77398e6364edef3041a8ba8d92f64",
    ),
    "fontconfig": (
        "https://gitlab.freedesktop.org/api/v4/projects/890/packages/generic/fontconfig/2.18.4/fontconfig-2.18.4.tar.xz",
        "95013637eff5f81d4871dd16cd098c273264c16d0f9f0b27cc43b81b2794bee3",
    ),
    "xcb-proto": (
        "https://xorg.freedesktop.org/archive/individual/proto/xcb-proto-1.17.0.tar.xz",
        "2c1bacd2110f4799f74de6ebb714b94cf6f80fb112316b1219480fd22562148c",
    ),
    "libxcb": (
        "https://xorg.freedesktop.org/archive/individual/lib/libxcb-1.17.0.tar.gz",
        "2c69287424c9e2128cb47ffe92171e10417041ec2963bceafb65cb3fcf8f0b85",
    ),
    "xkbcommon": (
        "https://github.com/xkbcommon/libxkbcommon/archive/xkbcommon-1.13.3.tar.gz",
        "b50339154ec5351fe985cfa874cd3367e1e656b2688a1f23f3ed856fbb94d6f2",
    ),
}


def archive(tools, name):
    """Where the download of that name is kept."""
    address = (TOOLS | SOURCES)[name][0]
    return tools / "downloads" / f"{name}-{address.rsplit('/', 1)[1]}"


def checked(file, name):
    """Stops everything when a file is not exactly the one expected."""
    with open(file, "rb") as content:
        found = hashlib.file_digest(content, "sha256").hexdigest()
    if found != (TOOLS | SOURCES)[name][1]:
        sys.exit(f"{file} is not the file expected: delete it and run build-linux.ps1 -Install")


def system(name):
    """A program of Windows itself: Git and others bring their own of the same name."""
    return Path(os.environ["SystemRoot"], "System32", name)


def unpack(file, folder):
    """Unpacks an archive in an empty folder, without the one folder a source archive holds."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    # Windows has its own tar, which reads .zip too and refuses to write outside of the folder.
    strip = [] if "bison" in file.name else ["--strip-components=1"]
    subprocess.run([system("tar.exe"), "-xf", file, "-C", folder, *strip], check=True)


def download(tools):
    (tools / "downloads").mkdir(parents=True, exist_ok=True)
    for name, (address, _) in (TOOLS | SOURCES).items():
        file = archive(tools, name)
        done = tools / name / "version"
        if name in TOOLS and done.exists() and done.read_text() == address:
            continue
        if not file.exists():
            print(f"downloading {address}", flush=True)
            part = file.with_name(file.name + ".part")
            # Python would trust the certificates of Windows one by one, the expired ones too.
            subprocess.run([system("curl.exe"), "-fsSL", "--proto", "=https", "--proto-redir",
                            "=https", "-o", part, address], check=True)
            checked(part, name)
            part.replace(file)
        if name in TOOLS:
            checked(file, name)
            unpack(file, tools / name)
            done.write_text(address)
            file.unlink()


def recipe():
    """What makes the libraries too old: a change in the files that make them."""
    files = ("linux-libraries.py", "linux-xcb.c", "linux-compiler.rs")
    return hashlib.sha256(b"".join((SCRIPTS / name).read_bytes() for name in files)).hexdigest()


class Library:
    """A library whose sources are unpacked in a folder, to compile some of its files."""

    def __init__(self, tools, work, name):
        self.tools, self.name, self.folder = tools, name, work / name
        self.inside = tools / "inside"
        checked(archive(tools, name), name)
        unpack(archive(tools, name), self.folder)

    def write(self, name, text):
        (self.folder / name).write_text(text, encoding="utf-8", newline="\n")

    def settings(self, name, values):
        """Writes a config.h."""
        self.write(name, "".join(f"#define {key} {value}\n" for key, value in values.items()))

    def run(self, *command):
        """Runs a command in the folder of the sources, so that it only names files from there."""
        # Python writes in the language of Windows unless told otherwise, and these are not.
        done = subprocess.run(
            list(map(str, command)), cwd=self.folder, capture_output=True, encoding="utf-8",
            errors="replace", env=os.environ | {"PYTHONUTF8": "1"},
        )
        if done.returncode != 0:
            sys.exit(f"{self.name}: {' '.join(map(str, command))}\n{done.stdout}{done.stderr}")
        return done.stdout

    def script(self, name, *arguments):
        """Runs a Python script of the library, which writes a part of its code."""
        self.run(sys.executable, "-I", "-X", "utf8", name, *arguments)

    def compile(self, library, files, *flags):
        """Compiles files into lib<library>.a."""
        def one(file):
            out = str(Path(file).with_suffix(".o")).replace("\\", "_").replace("/", "_")
            self.run(
                self.tools / "bin" / "cc.exe", "-O2", "-fPIC", "-ffunction-sections",
                "-fdata-sections", "-w", *flags, "-c", file, "-o", out,
            )
            return out

        with ThreadPoolExecutor(JOBS) as pool:
            objects = list(pool.map(one, files))
        out = self.inside / "lib" / f"lib{library}.a"
        self.run(self.tools / "bin" / "ar.exe", "rcs", out, *objects)

    def give(self, files, folder):
        """Leaves headers for the libraries that come next."""
        folder = self.inside / "include" / folder
        folder.mkdir(parents=True, exist_ok=True)
        for file in files:
            shutil.copy(self.folder / file, folder)


def quoted(text):
    return f'"{text}"'


def there(names):
    """What a config.h says of the functions and headers glibc 2.28 has."""
    return {f"HAVE_{name}": 1 for name in names.split()}


def expat(tools, work):
    library = Library(tools, work, "expat")
    library.settings("expat_config.h", there("GETENTROPY GETRANDOM SYSCALL_GETRANDOM UNISTD_H") | {
        "BYTEORDER": 1234,
        "XML_CONTEXT_BYTES": 1024,
        "XML_DTD": 1,
        "XML_GE": 1,
        "XML_NS": 1,
    })
    files = [f"lib/{path.name}" for path in sorted((library.folder / "lib").glob("*.c"))
             # The first one is for Windows; the others are read by xmltok.c, or for the BSDs.
             if path.stem not in ("random_rand_s", "random_arc4random", "random_arc4random_buf",
                                  "xmltok_impl", "xmltok_ns")]
    library.compile("expat", files, "-I.", "-DHAVE_EXPAT_CONFIG_H", "-DXML_STATIC")
    library.give(["lib/expat.h", "lib/expat_external.h"], ".")


def freetype(tools, work):
    """The program draws text without it: it only tells fontconfig what a font file holds, which
    takes none of the optional libraries."""
    library = Library(tools, work, "freetype")
    settings = (library.folder / "builds/unix/ftconfig.h.in").read_text(encoding="utf-8")
    settings = re.sub(r"#undef (HAVE_\w+)", r"#define \1 1", settings)
    library.write("include/freetype/config/ftconfig.h", settings)
    base = ("base bbox bdf bitmap cid debug fstype gasp glyph gxval init mm otval patent pfr stroke "
            "synth type1 winfnt").split()
    rest = ("autofit/autofit bdf/bdf bzip2/ftbzip2 cache/ftcache cff/cff cid/type1cid gzip/ftgzip "
            "hvf/hvf lzw/ftlzw pcf/pcf pfr/pfr psaux/psaux pshinter/pshinter psnames/psnames "
            "raster/raster sdf/sdf sfnt/sfnt smooth/smooth svg/svg truetype/truetype type1/type1 "
            "type42/type42 winfonts/winfnt").split()
    files = [f"src/base/ft{name}.c" for name in base] + [f"src/{name}.c" for name in rest]
    library.compile("freetype", ["builds/unix/ftsystem.c", *files],
                    "-Iinclude", "-DFT2_BUILD_LIBRARY")
    shutil.copytree(library.folder / "include", library.inside / "include/freetype2")


# fontconfig finds a name in a list with a function that gperf writes. gperf has no version for
# Windows, so these two do the same in a plain way.
OBJECT_NAMES = """
struct FcObjectTypeInfo { const char *name; int id; };
static const struct FcObjectTypeInfo FcObjectTypes[] = {
#define FC_OBJECT(NAME, Type, Cmp) { FC_##NAME, FC_##NAME##_OBJECT },
#include "fcobjs.h"
#undef FC_OBJECT
};

static const struct FcObjectTypeInfo *
FcObjectTypeLookup (register const char *str, register FC_GPERF_SIZE_T len)
{
    size_t i;
    (void) len;
    for (i = 0; i < sizeof (FcObjectTypes) / sizeof (FcObjectTypes[0]); i++)
        if (strcmp (FcObjectTypes[i].name, str) == 0)
            return &FcObjectTypes[i];
    return NULL;
}
"""
FAMILY_NAMES = """
struct FcGenericFamilyEntry { const char *name; uint32_t classification; };
/* In the order of their bytes, in lower case. */
static const struct FcGenericFamilyEntry families[] = {
%s
};

static const struct FcGenericFamilyEntry *
fc_generic_family_lookup (register const char *str, register FC_GPERF_SIZE_T len)
{
    size_t low = 0, high = sizeof (families) / sizeof (families[0]);
    (void) len;
    while (low < high) {
        size_t middle = low + (high - low) / 2;
        const unsigned char *name = (const unsigned char *) families[middle].name;
        const unsigned char *given = (const unsigned char *) str;
        int one, other;
        do {
            one = *given++;
            other = *name++;
            if (one >= 'A' && one <= 'Z')
                one += 'a' - 'A';
        } while (one && one == other);
        if (one == other)
            return &families[middle];
        if (one < other)
            high = middle;
        else
            low = middle + 1;
    }
    return NULL;
}
"""


def family_names(gperf):
    """The table of FAMILY_NAMES, from the list written for gperf."""
    entries = {}
    for name, value in re.findall(r'^"(.*)", (0x[0-9a-f]+)$', gperf, re.MULTILINE):
        # Only the letters of ASCII are the same in both cases, as for gperf.
        name = re.sub("[A-Z]", lambda letter: letter[0].lower(), name)
        if "\\" in name or name in entries:
            sys.exit(f"fontconfig: the family {name} was not expected")
        entries[name] = value
    if len(entries) != gperf.count(", 0x"):
        sys.exit("fontconfig: the list of families was not understood")
    lines = [f'{{ "{name}", {entries[name]} }},'
             for name in sorted(entries, key=lambda name: name.encode())]
    return FAMILY_NAMES % "\n".join(lines)


def fontconfig(tools, work):
    library = Library(tools, work, "fontconfig")
    version = "2.18.4"
    functions = (
        "DIRENT_H DLFCN_H FCNTL_H INTTYPES_H SCHED_H STDINT_H STDIO_H STDLIB_H STRINGS_H STRING_H "
        "SYS_MOUNT_H SYS_PARAM_H SYS_STATFS_H SYS_STATVFS_H SYS_STAT_H SYS_TYPES_H SYS_VFS_H "
        "UNISTD_H WCHAR_H FSTATFS FSTATVFS GETOPT GETOPT_LONG GETPAGESIZE LINK LRAND48 LSTAT "
        "MKDTEMP MKOSTEMP MKSTEMP MMAP POSIX_FADVISE RAND RANDOM RANDOM_R RAND_R "
        "READLINK SCHED_YIELD STRDUP STRERROR STRERROR_R SYMLINK USELOCALE VASPRINTF VPRINTF "
        "VSNPRINTF C99_VSNPRINTF GNU_STRERROR_R INTEL_ATOMIC_PRIMITIVES STDATOMIC_PRIMITIVES PTHREAD "
        "PTHREAD_PRIO_INHERIT STRUCT_DIRENT_D_TYPE STRUCT_STATFS_F_FLAGS STRUCT_STAT_ST_MTIM "
        "FT_DONE_MM_VAR FT_GET_BDF_PROPERTY FT_GET_PS_FONT_INFO FT_GET_X11_FONT_FORMAT "
        "FT_HAS_PS_GLYPH_NAMES VA_COPY"
    )
    library.settings("config.h", {"_GNU_SOURCE": 1} | there(functions) | {
        "ALIGNOF_DOUBLE": 8,
        "ALIGNOF_VOID_P": 8,
        "SIZEOF_VOID_P": 8,
        "ENABLE_FREETYPE": 1,
        "FC_GPERF_SIZE_T": "size_t",
        "FLEXIBLE_ARRAY_MEMBER": "",
        "FC_VERSION_MAJOR": version.split(".")[0],
        "FC_VERSION_MINOR": version.split(".")[1],
        "FC_VERSION_MICRO": version.split(".")[2],
        "PACKAGE_VERSION": quoted(version),
        "GETTEXT_PACKAGE": quoted("fontconfig"),
        # Where Linux keeps the fonts, their settings and what fontconfig remembers of them.
        "FC_DEFAULT_FONTS": quoted("<dir>/usr/share/fonts</dir>"),
        "FC_CACHEDIR": quoted("/var/cache/fontconfig"),
        "CONFIGDIR": quoted("/etc/fonts/conf.d"),
        "FONTCONFIG_PATH": quoted("/etc/fonts"),
        "FC_TEMPLATEDIR": quoted("/usr/share/fontconfig/conf.avail"),
    })

    build = (library.folder / "meson.build").read_text(encoding="utf-8")
    numbers = {name: re.search(rf"^{name} = (\d+)$", build, re.MULTILINE)[1]
               for name in ("cacheversion", "cachemincompat", "cachesnapversion")}
    if numbers["cachesnapversion"] != "0":
        sys.exit("fontconfig: a version that is not final was not expected")
    header = (library.folder / "fontconfig/fontconfig.h.in").read_text(encoding="utf-8")
    for name, value in (("CACHE_VERSION", numbers["cacheversion"]), ("CACHE_SNAP_VERSION", "0"),
                        ("CACHE_MIN_COMPAT_VERSION", numbers["cachemincompat"]),
                        ("NEXT_CACHE_VERSION", "0")):
        header = header.replace(f"@{name}@", value)
    library.write("fontconfig/fontconfig.h", header)
    library.write("src/fcstdint.h", "#include <stdint.h>\n")

    library.script("fc-case/fc-case.py", "fc-case/CaseFolding.txt",
                   "--template", "fc-case/fccase.tmpl.h", "--output", "fc-case/fccase.h")
    library.script("fc-const/fc-const.py", "fc-const/fcconst.list", "src/fcobjs.h",
                   "--output", "fc-const/fcconst.h")
    # The order of the languages counts: it is written in the files that remember the fonts.
    languages = (library.folder / "fc-lang/meson.build").read_text(encoding="utf-8")
    languages = re.findall(r"^  '(\w+\.orth)',$", languages.split("]")[0], re.MULTILINE)
    library.script("fc-lang/fc-lang.py", *languages, "--template", "fc-lang/fclang.tmpl.h",
                   "--output", "fc-lang/fclang.h", "--directory", "fc-lang")
    library.script("fc-genericfamily/fc-genericfamily.py", "-d", "fc-genericfamily",
                   "-o", "families.gperf")
    gperf = (library.folder / "families.gperf").read_text(encoding="utf-8")
    library.write("fc-genericfamily/fcgenericfamily.h", family_names(gperf))
    library.write("src/fcobjshash.h", OBJECT_NAMES)
    public = ["fontconfig/fontconfig.h", "src/fcdeprecate.h", "fontconfig/fcprivate.h"]
    library.script("src/makealias.py", "src", "src/fcalias.h", "src/fcaliastail.h", *public)
    library.script("src/makealias.py", "src", "src/fcftalias.h", "src/fcftaliastail.h",
                   "fontconfig/fcfreetype.h")

    sources = (library.folder / "src/meson.build").read_text(encoding="utf-8")
    sources = re.findall(r"^  '(\w+\.c)',$", sources, re.MULTILINE)
    include = library.inside / "include"
    library.compile("fontconfig", [f"src/{name}" for name in ["fcpat.c", *sources]],
                    "-DHAVE_CONFIG_H", "-I.", "-Isrc", "-Ifc-lang", "-Ifc-const",
                    "-Ifc-genericfamily", f"-I{include}", f"-I{include / 'freetype2'}")


def xcb(tools, work):
    """The keyboard part of libxcb, which a computer may lack, and the headers. Its code is generated
    from the description of the X11 protocol."""
    protocol = Library(tools, work, "xcb-proto")
    library = Library(tools, work, "libxcb")
    for part in ("xproto", "xkb"):
        library.script("src/c_client.py", "-c", "libxcb 1.17.0", "-l", "X Version 11", "-s", "3",
                       "-p", protocol.folder, protocol.folder / "src" / f"{part}.xml")
    library.give(["src/xcb.h", "src/xcbext.h", "xproto.h", "xkb.h"], "xcb")
    library.compile("xcb-xkb", ["xkb.c"], "-I.", "-Isrc")
    shutil.copy(SCRIPTS / "linux-xcb.c", library.folder)
    library.compile("xcb", ["linux-xcb.c"])


def xkbcommon(tools, work):
    library = Library(tools, work, "xkbcommon")
    functions = ("UNISTD_H DIRENT_H XKB_EXTENSIONS_DIRECTORIES __BUILTIN_EXPECT EACCESS EUIDACCESS "
                 "MMAP MKOSTEMP POSIX_FALLOCATE STRNDUP ASPRINTF OPEN_MEMSTREAM SECURE_GETENV "
                 "REAL_PATH NEWLOCALE")
    library.settings("config.h", {"_GNU_SOURCE": 1} | there(functions) | {
        "EXIT_INVALID_USAGE": 2,
        "LIBXKBCOMMON_VERSION": quoted("1.13.3"),
        "LIBXKBCOMMON_TOOL_PATH": quoted("/usr/libexec/xkbcommon"),
        # Where Linux keeps the keyboards.
        "DFLT_XKB_LEGACY_ROOT": quoted("/usr/share/X11/xkb"),
        "DFLT_XKB_CONFIG_ROOT": quoted("/usr/share/X11/xkb"),
        "DFLT_XKB_CONFIG_EXTRA_PATH": quoted("/etc/xkb"),
        "DFLT_XKB_CONFIG_VERSIONED_EXTENSIONS_PATH": quoted("/usr/share/xkeyboard-config-2.d"),
        "DFLT_XKB_CONFIG_UNVERSIONED_EXTENSIONS_PATH": quoted("/usr/share/xkeyboard-config.d"),
        "XLOCALEDIR": quoted("/usr/share/X11/locale"),
        "DEFAULT_XKB_RULES": quoted("evdev"),
        "DEFAULT_XKB_MODEL": quoted("pc105"),
        "DEFAULT_XKB_LAYOUT": quoted("us"),
        "DEFAULT_XKB_VARIANT": "NULL",
        "DEFAULT_XKB_OPTIONS": "NULL",
    })
    library.run(tools / "bison/win_bison.exe", "--defines=src/xkbcomp/parser.h",
                "-o", "src/xkbcomp/parser.c", "-p", "_xkbcommon_", "src/xkbcomp/parser.y")
    build = (library.folder / "meson.build").read_text(encoding="utf-8")
    flags = ("-std=c11", "-fno-strict-aliasing", "-I.", "-Iinclude", "-Isrc", "-Isrc/xkbcomp",
             f"-I{library.inside / 'include'}")
    for name, variable, more in (("xkbcommon", "libxkbcommon_sources", ["src/xkbcomp/parser.c"]),
                                 ("xkbcommon-x11", "libxkbcommon_x11_sources", [])):
        listed = build.split(f"{variable} = [", 1)[1].split("]", 1)[0]
        library.compile(name, re.findall(r"'(src/[^']+\.c)'", listed) + more, *flags)


def build(tools):
    inside, work, kept = tools / "inside", tools / "work", tools / "inside" / "recipe"
    if kept.exists() and kept.read_text() == recipe():
        return
    missing = [name for name in SOURCES if not archive(tools, name).exists()]
    missing += [name for name in TOOLS if not (tools / name / "version").exists()]
    if missing:
        sys.exit(f"{', '.join(missing)}: not there. Run build-linux.ps1 -Install, which downloads.")
    print("compiling the C libraries", flush=True)
    for folder in (inside, work):
        shutil.rmtree(folder, ignore_errors=True)
    (inside / "lib").mkdir(parents=True)
    for library in (expat, freetype, fontconfig, xcb, xkbcommon):
        library(tools, work)
    shutil.rmtree(work, ignore_errors=True)
    kept.write_text(recipe())


if __name__ == "__main__":
    actions = {"download": download, "build": build}
    if len(sys.argv) != 3 or sys.argv[2] not in actions:
        sys.exit(__doc__)
    actions[sys.argv[2]](Path(sys.argv[1]).resolve())
