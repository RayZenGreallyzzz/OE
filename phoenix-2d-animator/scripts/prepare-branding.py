"""Prepare bundled branding from the two reference PNG files in the repository root."""
from pathlib import Path
from PIL import Image, ImageOps, ImageFilter

project = Path(__file__).resolve().parents[1]
root = project.parent
icon_source = root / "Неоновая магическая эмблема пламени.png"
splash_source = root / "Неоновая медитация космического суриката.png"

icon_target = project / "app/src/main/res/drawable-nodpi/ic_phoenix_art.png"
splash_target = project / "app/src/main/assets/branding/splash.jpg"
for path in (icon_source, splash_source):
    if not path.is_file():
        raise FileNotFoundError(path)
icon_target.parent.mkdir(parents=True, exist_ok=True)
splash_target.parent.mkdir(parents=True, exist_ok=True)

with Image.open(icon_source) as source:
    art = ImageOps.exif_transpose(source).convert("RGBA")
    # Keep the entire supplied icon, including its neon frame.
    art.thumbnail((512, 512), Image.Resampling.LANCZOS)
    canvas = Image.new("RGBA", (512, 512), (11, 9, 25, 255))
    canvas.alpha_composite(art, ((512 - art.width)//2, (512 - art.height)//2))
    canvas.save(icon_target, optimize=True)
    # Android adaptive icon masks the central 72/108 of the layer.
    # Extend the artwork edge-to-edge behind that mask rather than inset it.
    adaptive = ImageOps.fit(art.convert("RGB"), (768, 768), method=Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(28))
    inner = ImageOps.fit(art.convert("RGB"), (560, 560), method=Image.Resampling.LANCZOS)
    mask = Image.new("L", (560, 560), 255)
    # The visible icon is the central mask; extend colored artwork to its edges.
    adaptive.paste(inner, (104, 104), mask)
    adaptive.save(icon_target.with_name("ic_phoenix_adaptive.png"), optimize=True)
    launcher = project / "app/src/main/res/mipmap-anydpi-v26/ic_phoenix_launcher.xml"
    launcher.parent.mkdir(parents=True, exist_ok=True)
    launcher.write_text('<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android"><background android:drawable="@drawable/ic_phoenix_adaptive"/><foreground android:drawable="@android:color/transparent"/></adaptive-icon>', encoding="utf-8")

with Image.open(splash_source) as source:
    art = ImageOps.exif_transpose(source).convert("RGB")
    # Preserve aspect ratio and the complete character.
    art.thumbnail((1600, 1600), Image.Resampling.LANCZOS)
    art.save(splash_target, quality=92, optimize=True)
    print("Splash:", art.size)

print("Icon:", icon_target, icon_target.stat().st_size, "bytes")
print("Splash:", splash_target, splash_target.stat().st_size, "bytes")
