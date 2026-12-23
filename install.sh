#!/usr/bin/env bash
set -euo pipefail

echo "◈ Building ADI Code (release)..."
cargo build --release

mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
install -m 755 target/release/adi-code "$HOME/.local/bin/adi-code"

python3 - <<'EOF'
import os, struct, zlib

W, H = 256, 256
buf = bytearray(W * H * 4)

def set_px(x, y, r, g, b, a=255):
    if 0 <= x < W and 0 <= y < H:
        i = (y * W + x) * 4
        buf[i:i+4] = bytes((r, g, b, a))

def blend_px(x, y, r, g, b, a):
    if 0 <= x < W and 0 <= y < H and a > 0:
        i = (y * W + x) * 4
        inv = 255 - a
        buf[i] = (buf[i] * inv + r * a) // 255
        buf[i+1] = (buf[i+1] * inv + g * a) // 255
        buf[i+2] = (buf[i+2] * inv + b * a) // 255
        buf[i+3] = max(buf[i+3], a)

radius, pad = 56, 12
for y in range(H):
    for x in range(W):
        dx = max(pad + radius - x, 0, x - (W - pad - radius))
        dy = max(pad + radius - y, 0, y - (H - pad - radius))
        d = (dx * dx + dy * dy) ** 0.5
        if d <= radius:
            t = (x * 0.6 + y * 0.4) / W
            r, g, b = int(12 + 18 * t), int(15 + 16 * t), int(24 + 36 * t)
            if d >= radius - 3.5:
                r, g, b = int(86 + 77 * t), int(212 - 99 * t), int(221 + 26 * t)
            set_px(x, y, r, g, b, 255)

def line(x0, y0, x1, y1, width, color):
    r, g, b = color
    vx, vy = x1 - x0, y1 - y0
    l2 = vx * vx + vy * vy
    if l2 == 0:
        return
    hw = width / 2.0
    for y in range(max(0, int(min(y0, y1) - width - 2)), min(H, int(max(y0, y1) + width + 3))):
        for x in range(max(0, int(min(x0, x1) - width - 2)), min(W, int(max(x0, x1) + width + 3))):
            t = max(0.0, min(1.0, ((x - x0) * vx + (y - y0) * vy) / l2))
            dist = ((x - (x0 + t * vx)) ** 2 + (y - (y0 + t * vy)) ** 2) ** 0.5
            if dist <= hw:
                blend_px(x, y, r, g, b, 255)
            elif dist <= hw + 1.4:
                blend_px(x, y, r, g, b, int(255 * (1.0 - (dist - hw) / 1.4)))

line(94, 80, 50, 128, 16, (86, 212, 221))
line(50, 128, 94, 176, 16, (86, 212, 221))
line(162, 80, 206, 128, 16, (56, 211, 159))
line(206, 128, 162, 176, 16, (56, 211, 159))
line(146, 66, 110, 190, 15, (163, 113, 247))

def chunk(t, d):
    return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)

raw = b"".join(b"\x00" + bytes(buf[y * W * 4:(y + 1) * W * 4]) for y in range(H))
ihdr = struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

icon_path = os.path.expanduser("~/.local/share/icons/hicolor/256x256/apps/adi-code.png")
with open(icon_path, "wb") as f:
    f.write(png)
EOF

cat > "$HOME/.local/share/applications/adi-code.desktop" <<EOF
[Desktop Entry]
Name=ADI Code
Comment=Fast, themed native Rust LeetCode desktop IDE
Exec=$HOME/.local/bin/adi-code
Icon=adi-code
Terminal=false
Type=Application
Categories=Development;IDE;
StartupWMClass=adi-code
Keywords=leetcode;coding;algorithms;dsa;adicode;python;
EOF
chmod 755 "$HOME/.local/share/applications/adi-code.desktop"

command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -f "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo "✓ Installed ADI Code to $HOME/.local/bin/adi-code"
echo "  Launch it from your app launcher or run: adi-code"
