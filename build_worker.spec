# -*- mode: python ; coding: utf-8 -*-
"""
PyInstaller spec：把 worker.py 打包成独立的单文件控制台程序

用法::

    pyinstaller build_worker.spec --noconfirm

产物：dist/semi-utils-worker（Windows 下为 semi-utils-worker.exe）

该二进制刻意排除 Flask / Werkzeug / pystray 等 GUI/Web 依赖，只保留图像处理所需
的运行时，并额外收集 config/fonts、config/logos 等资源，方便开箱即用。
"""
import os
import sys
from pathlib import Path

SPEC_DIR = Path(os.path.abspath(SPECPATH))
ROOT = SPEC_DIR

# 需要随二进制一起分发的只读资源（如目录不存在则自动跳过）
DATA_SOURCES = [
    (ROOT / 'config' / 'fonts', 'config/fonts'),
    (ROOT / 'config' / 'logos', 'config/logos'),
    (ROOT / 'config' / 'templates', 'config/templates'),
    (ROOT / 'config' / 'config.ini', 'config'),
]

datas = [(str(src), dst) for src, dst in DATA_SOURCES if Path(src).exists()]

hiddenimports = [
    'processor.filters',
    'processor.generators',
    'processor.mergers',
    'processor.types',
    'core.configs',
    'core.jinja2renders',
    'core.logger',
    'core.util',
    'pillow_heif',
    'PIL',
    'PIL.Image',
    'PIL.ImageOps',
    'PIL.ImageFont',
    'PIL.ImageDraw',
    'PIL.ImageFilter',
    'PIL.ImageColor',
    'jinja2',
    'numpy',
    'loguru',
    'tomli',
]

excludes = [
    'flask',
    'werkzeug',
    'pystray',
    'tkinter',
    'matplotlib',
    'scipy',
    'pandas',
    'pytest',
    'IPython',
]

a = Analysis(
    ['worker.py'],
    pathex=[str(ROOT)],
    binaries=[],
    datas=datas,
    hiddenimports=hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=excludes,
    noarchive=False,
)

pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    a.binaries,
    a.datas,
    [],
    name='semi-utils-worker',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=True,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=True,
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
)
