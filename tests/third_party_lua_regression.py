"""Offline smoke tests for pinned upstream Automation modules.

Run from source with the same ABI library as mobile_abi_regression.py.
The upstream checkout paths are supplied by CI; this test never downloads
or installs packages from a DependencyControl feed.
"""
import argparse
import ctypes
import os
from pathlib import Path

from mobile_abi_regression import ROOT, INCLUDES, macro_names


def lua_string(path):
    # Decimal byte escapes also keep Windows separators and Unicode intact.
    return '"' + ''.join(f"\\{byte:03}" for byte in os.fsencode(path)) + '"'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--yutils", type=Path, required=True)
    parser.add_argument("--dependency-control", type=Path, required=True)
    args = parser.parse_args()
    os.environ["VELNOSUB_AEGIINC"] = str(INCLUDES)
    os.environ["VELNOSUB_DATA_DIR"] = str(ROOT)
    abi = ctypes.CDLL("libvelnosub-abi.so")
    abi.velnosub_abi_last_error.restype = ctypes.c_char_p
    assert abi.velnosub_abi_init(bytes(ROOT / "src/libresrc/default_config.json")) == 0

    paths = [
        args.yutils.resolve() / "src",
        args.dependency_control.resolve() / "modules",
    ]
    prefix = ";".join(str(path / "?.lua") for path in paths) + ";"
    script = f"package.path = {lua_string(prefix)} .. package.path\n" + """
local respected = false
pairs(setmetatable({}, {__pairs = function()
    respected = true
    return function() return nil end
end}))
assert(respected, "LuaJIT must support Lua 5.2 __pairs")
local yutils = require("Yutils")
local x1, y1, x2, y2 = yutils.shape.bounding("m 0 0 l 10 0 10 20 0 20")
assert(x1 == 0 and y1 == 0 and x2 == 10 and y2 == 20)
assert(yutils.math.distance(3, 4) == 5)
local versions = require("l0.DependencyControl.SemanticVersion")
assert(versions:check("1.2.3", "1.2.0"))
assert(not versions:check("1.2.0", "1.2.3"))
aegisub.register_macro("Upstream geometry and versions", "", function() end)
"""
    assert b"Upstream geometry and versions" in macro_names(abi, script.encode())
    print("Lua 5.2 compatibility, upstream Yutils and DependencyControl version checks passed")


if __name__ == "__main__":
    main()
