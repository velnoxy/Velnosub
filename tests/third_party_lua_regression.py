"""Offline smoke tests for pinned upstream Automation modules.

Run from source with the same ABI library as mobile_abi_regression.py.
The upstream checkout paths are supplied by CI; this test never downloads
or installs packages from a DependencyControl feed.
"""
import argparse
import ctypes
import os
import tempfile
from pathlib import Path

from mobile_abi_regression import ROOT, INCLUDES, macro_names


def lua_string(path):
    # Decimal byte escapes also keep Windows separators and Unicode intact.
    return '"' + ''.join(f"\\{byte:03}" for byte in os.fsencode(path)) + '"'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--yutils", type=Path, required=True)
    parser.add_argument("--dependency-control", type=Path, required=True)
    parser.add_argument("--ill", type=Path, required=True)
    parser.add_argument("--requireffi", type=Path, required=True)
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
    # Exercise the real DependencyControl entry point with an isolated
    # writable profile; no updater/feed/network operations are requested.
    with tempfile.TemporaryDirectory(prefix="velnosub-depctrl-") as profile:
        names = ("VELNOSUB_USER_DIR", "VELNOSUB_CACHE", "VELNOSUB_DATA_DIR")
        previous = {name: os.environ.get(name) for name in names}
        try:
            for name in names:
                os.environ[name] = profile
            script = f"package.path = {lua_string(prefix)} .. package.path\n" + """
local dc = require("l0.DependencyControl")
assert(dc.SemanticVersion:check("1.2.3", "1.2.0"))
assert(require("json").decode('{"answer":42}').answer == 42)
aegisub.register_macro("DependencyControl Core", "", function() end)
"""
            assert b"DependencyControl Core" in macro_names(abi, script.encode())
            assert (Path(profile) / "config/l0.DependencyControl.json").is_file()
        finally:
            for name, value in previous.items():
                if value is None:
                    os.environ.pop(name, None)
                else:
                    os.environ[name] = value
    print("Upstream DependencyControl core initialization and configuration passed")

    # Run ILL in its supported standalone mode, independently of the
    # DependencyControl updater. Load its real JSON dependency explicitly.
    paths = [args.ill.resolve() / "modules", args.requireffi.resolve()]
    prefix = ";".join(str(path / "?.lua") for path in paths) + ";"
    json_module = args.dependency_control.resolve() / "modules/l0/dkjson/vendor/dkjson.lua"
    script = (
        f"package.path = {lua_string(prefix)} .. package.path\n"
        f"package.loaded.json = assert(loadfile({lua_string(json_module)}))()\n"
        + """
local clipper = require("clipper2.clipper2")
local function rectangle(x, y, w, h)
    local p = clipper.path.new()
    p:push({x=x,y=y}, {x=x+w,y=y}, {x=x+w,y=y+h}, {x=x,y=y+h})
    local paths = clipper.paths.new()
    paths:add(p)
    return paths
end
local result = rectangle(0, 0, 10, 10):intersection(rectangle(5, 5, 10, 10))
assert(result:len() == 1)
local p = result:get(1)
assert(p:len() == 4)
local area = 0
for i=1,p:len() do
    local a, b = p:get(i), p:get(i % p:len() + 1)
    area = area + a.x*b.y - a.y*b.x
end
assert(math.abs(math.abs(area)/2 - 25) < 0.001)
local ill = require("ILL.ILL")
local point = ill.Point(2, 3)
point:move(4, 5)
assert(point.x == 6 and point.y == 8)
aegisub.register_macro("ILL and Clipper geometry", "", function() end)
"""
    )
    assert b"ILL and Clipper geometry" in macro_names(abi, script.encode())
    print("Upstream ILL and native Clipper2 intersection checks passed")


if __name__ == "__main__":
    main()
