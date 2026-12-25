"""The prototypes and structures of the package are those of the header."""

import ast
import ctypes
import re
import unittest
from pathlib import Path

from heartwood import _library

ROOT = Path(__file__).resolve().parents[2]
HEADER = ROOT / "crates" / "heartwood-capi" / "include" / "heartwood.h"
# The header names these structures and never describes them.
OBJECTS = {"void", *re.findall(r"typedef struct (\w+) \1;", HEADER.read_text("utf-8"))}
NUMBERS = {
    "double": ctypes.c_double,
    "float": ctypes.c_float,
    "int32_t": ctypes.c_int32,
    "uint8_t": ctypes.c_uint8,
    "uint32_t": ctypes.c_uint32,
    "uint64_t": ctypes.c_uint64,
    "size_t": ctypes.c_size_t,
}


def kind(text):
    """The ctypes type of a C type such as `const HwBody *const *`."""
    stars = text.count("*")
    base = re.sub(r"\bconst\b|\*", " ", text).split()[0]
    if base == "char" or (base == "uint8_t" and stars == 1):
        base, stars = ctypes.c_char_p, stars - 1
    elif base in OBJECTS or (base in NUMBERS and stars == 2):
        base, stars = ctypes.c_void_p, stars - 1
    else:
        base = NUMBERS.get(base) or getattr(_library, base)
    for _ in range(stars):
        base = ctypes.POINTER(base)
    return base


def _spelled(type_):
    """How `_library.py` writes a type."""
    names = [n for n, t in vars(_library).items() if t is type_ and not n.startswith("_")]
    if names:
        # The names of that file, such as OBJECT, say more than c_void_p.
        return min(names, key=lambda n: (n.startswith("c_"), n))
    return f"POINTER({type_._type_.__name__})"


def split(text):
    """Type and names of `double x, y` or `uint32_t faces[2]`."""
    first, *more = text.split(",")
    base, name = re.fullmatch(r"(.*?[\s*])(\w+(?:\[\d+\])*)", first.strip(), re.S).groups()
    return base, [name, *(m.strip() for m in more)]


class Header(unittest.TestCase):
    def setUp(self):
        self.text = re.sub(r"/\*.*?\*/", " ", HEADER.read_text("utf8"), flags=re.S)

    def test_functions(self):
        found = {}
        for result, name, arguments in re.findall(
            r"HW_API\s+([\w\s*]+?)\s*\b(hw_\w+)\(([^)]*)\)", self.text
        ):
            arguments = [] if arguments.strip() == "void" else arguments.split(",")
            found[name] = (result, [kind(split(a)[0]) for a in arguments])
        self.assertGreater(len(found), 70)
        for name, (result, arguments) in found.items():
            with self.subTest(name):
                if result == "HwStatus":
                    line = ", ".join(map(_spelled, arguments))
                    line = f'FUNCTIONS in _library.py needs the line "{name}": [{line}],'
                    self.assertEqual(_library.FUNCTIONS.get(name), arguments, line)
                else:
                    self.assertEqual(arguments, [])
                    self.assertEqual(_library.ANSWERS[name], kind(result))
        self.assertEqual(set(found), {*_library.FUNCTIONS, *_library.ANSWERS})

    def test_structures(self):
        found = re.findall(r"typedef struct \w+ \{(.*?)\} (\w+);", self.text, re.S)
        self.assertGreater(len(found), 20)
        for body, name in found:
            fields = []
            for line in filter(None, map(str.strip, body.split(";"))):
                base, names = split(line)
                for field in names:
                    field, *sizes = re.findall(r"\w+", field)
                    # Pointers in structures lead to memory of the library, except in those
                    # that a caller fills.
                    given = "char" in base or name.endswith("Filter")
                    type_ = ctypes.c_void_p if "*" in base and not given else kind(base)
                    for size in reversed(sizes):
                        type_ = type_ * int(size)
                    fields.append((field, type_))
            with self.subTest(name):
                self.assertEqual(getattr(_library, name)._fields_, fields)

    def test_constants(self):
        constants = dict(re.findall(r"#define (HW_\w+) (\S+)", self.text))
        self.assertEqual(int(constants["HW_ABI_VERSION"]), _library.ABI_VERSION)
        self.assertEqual(int(constants["HW_NONE"].rstrip("u"), 16), _library.NONE)
        errors = [k for k in constants if k.startswith("HW_ERROR_")]
        self.assertEqual([int(constants[k]) for k in errors], list(range(1, len(errors) + 1)))
        self.assertEqual(len(errors), len(_library.ERRORS))

    def test_the_package_is_valid_in_python_3_9(self):
        for file in (ROOT / "python").rglob("*.py"):
            with self.subTest(file.name):
                ast.parse(file.read_text("utf8"), feature_version=(3, 9))
