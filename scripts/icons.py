#!/usr/bin/env python3
"""Membuat ikon tiap sistem dari assets/icons/*.svg. Butuh Google Chrome dan Pillow.

Linux:   lingkaran. Di tema gaya macOS, src/dock_icon.rs memakai macos.svg.
macOS:   kotak membulat dengan jarak tepi sesuai kisi ikon macOS.
Windows: lingkaran yang memenuhi kanvas.
"""
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

icons = Path(__file__).resolve().parent.parent / "assets" / "icons"


def render(name):
    with tempfile.TemporaryDirectory() as folder:
        page, shot = Path(folder, "page.html"), Path(folder, "shot.png")
        page.write_text(
            "<style>*{margin:0}img{width:1024px;height:1024px;display:block}</style>"
            f"<img src='file://{icons / name}'>"
        )
        subprocess.run(
            ["google-chrome", "--headless", f"--user-data-dir={folder}/profile", "--allow-file-access-from-files",
             "--default-background-color=00000000", "--window-size=1024,1024", f"--screenshot={shot}", f"file://{page}"],
            check=True, capture_output=True,
        )
        return Image.open(shot).convert("RGBA")


circle = render("icon.svg")
circle.resize((256, 256), Image.LANCZOS).save(icons / "linux.png", optimize=True)
circle.resize((64, 64), Image.LANCZOS).save(icons / "tray.png", optimize=True)
circle.crop(circle.getbbox()).resize((256, 256), Image.LANCZOS).save(
    icons / "windows.ico", sizes=[(size, size) for size in (16, 20, 24, 32, 40, 48, 64, 128, 256)]
)
render("macos.svg").save(icons / "macos.icns")
