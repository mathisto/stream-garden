"""Copy NVIDIA's DLSS runtime next to a DLSS build of Stream Garden.

A build with `--features dlss` links NVIDIA's NGX loader statically, but the DLSS model itself is
a DLL the driver loads at run time from the folder the exe sits in. This copies it there from the
SDK, with the SDK's license, and prints what else a shipped build must carry.

    python -P tools/dlss_dll.py [EXE_DIR]

EXE_DIR defaults to target/release, or $CARGO_TARGET_DIR/release when that is set. The SDK is
found through DLSS_SDK, the same variable the build reads.
"""

import os
import platform
import shutil
import sys
from pathlib import Path


def main() -> int:
    sdk = os.environ.get("DLSS_SDK")
    if not sdk:
        print("DLSS_SDK is not set: point it at the DLSS SDK folder (see the README).")
        return 1
    sdk = Path(sdk)
    if len(sys.argv) > 1:
        exe_dir = Path(sys.argv[1])
    else:
        target = os.environ.get("CARGO_TARGET_DIR", "target")
        exe_dir = Path(target) / "release"
    if not exe_dir.is_dir():
        print(f"{exe_dir} does not exist: build first, or pass the exe's folder.")
        return 1

    if platform.system() == "Windows":
        lib = sdk / "lib" / "Windows_x86_64" / "rel" / "nvngx_dlss.dll"
    else:
        lib = sdk / "lib" / "Linux_x86_64" / "rel" / "libnvidia-ngx-dlss.so.310.9.1"
    if not lib.is_file():
        print(f"{lib} is missing: is DLSS_SDK the v310.9.1 SDK?")
        return 1

    # The release DLL only: the one in dev/ draws a debug overlay and must not ship.
    shutil.copy2(lib, exe_dir / lib.name)
    shutil.copy2(sdk / "LICENSE.txt", exe_dir / "NVIDIA_DLSS_LICENSE.txt")
    print(f"copied {lib.name} and NVIDIA_DLSS_LICENSE.txt to {exe_dir}")
    print(
        "To ship this build, also include the notices in sections 9.5 and 9.6 of\n"
        f"{sdk / 'doc' / 'DLSS_Programming_Guide_Release.pdf'} (programming guide, section 4.2.3)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
