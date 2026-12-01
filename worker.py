#!/usr/bin/env python3
"""
Semi-Utils 无 Flask 的 NDJSON stdio 边车工作进程 (sidecar worker)

设计要点：

* ``sys.stdout`` 严格保留给 NDJSON 协议行，一行一个 JSON 对象，绝不混入日志。
* 所有日志（loguru 控制台输出）都写入 ``sys.stderr``，并可选写入 ``log_dir``。
* 从 ``sys.stdin`` 逐行读取 JSON 命令，直到 EOF。
* ``process_batch`` 在后台线程运行，因此 stdin 始终可以响应 ``cancel`` 等命令。

既可以直接 ``python worker.py`` 运行，也可以被 PyInstaller 打包为单文件可执行程序
（见 ``build_worker.spec``）。

协议示例::

    -> {"id": "1", "cmd": "ping"}
    <- {"id": "1", "type": "result", "ok": true, "data": {"status": "pong"}}

命令一览：

* ``ping`` / ``get_exif`` / ``preview_heic`` / ``process_batch`` / ``cancel`` / ``shutdown``
* ``make_thumbnail``：任意格式（JPG / PNG / HEIC / HEIF）生成缩略图
* ``render_preview``：按模板快速渲染带水印的预览图，支持 ``style_overrides``
"""
import argparse
import copy
import hashlib
import json
import multiprocessing
import os
import sys
import threading
import tempfile
import traceback
from concurrent.futures import ThreadPoolExecutor, FIRST_COMPLETED, wait
from pathlib import Path
from typing import Any, Dict, List, Optional

DEFAULT_MAX_WORKERS = 4
DEFAULT_PREVIEW_MAX_SIZE = 1600
DEFAULT_RENDER_PREVIEW_MAX_SIZE = 1440
DEFAULT_THUMBNAIL_MAX_SIZE = 320
PREVIEW_CACHE_DIR_NAME = 'semi-utils-preview'

ROUNDED_CORNER = 'rounded_corner'
SHADOW = 'shadow'
BLUR = 'blur'

_stdout_lock = threading.Lock()


# ==================== 协议输出 ====================

def emit(payload: Dict[str, Any]) -> None:
    """线程安全地写出一行 NDJSON 到 stdout"""
    line = json.dumps(payload, ensure_ascii=False)
    try:
        with _stdout_lock:
            sys.stdout.write(line + '\n')
            sys.stdout.flush()
    except (BrokenPipeError, ValueError):
        # 宿主进程已经关闭了管道：静默退出，不要污染 stderr 或崩溃后台线程
        pass


def _configure_stdio() -> None:
    """stdin/stdout 统一使用 UTF-8 + LF，避免 Windows 下的编码/换行问题"""
    for stream, kwargs in (
        (sys.stdin, {'encoding': 'utf-8', 'errors': 'replace'}),
        (sys.stdout, {'encoding': 'utf-8', 'errors': 'replace', 'newline': '\n', 'line_buffering': True}),
    ):
        try:
            stream.reconfigure(**kwargs)
        except Exception:  # pragma: no cover - 非标准流（如被替换为 StringIO）时忽略
            pass


# ==================== 命令行参数 ====================

def parse_args(argv: Optional[List[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog='semi-utils-worker',
        description='Semi-Utils NDJSON stdio sidecar worker (zero Flask)',
    )
    parser.add_argument('--data-dir', default=None,
                        help='可写数据目录（config.ini / templates/），默认 ./config')
    parser.add_argument('--resource-dir', default=None,
                        help='只读资源目录（fonts/ / logos/），默认 ./config')
    parser.add_argument('--exiftool-path', default=None,
                        help='exiftool 可执行文件路径（默认自动查找）')
    parser.add_argument('--log-dir', default=None,
                        help='日志目录，默认 ./logs')
    parser.add_argument('--log-level', default=None,
                        help='日志级别，默认 INFO')
    return parser.parse_args(argv)


def apply_environment(args: argparse.Namespace) -> None:
    """
    在导入 core.* 之前把 CLI 参数写入环境变量

    core.configs / core.util 在导入时会读取这些环境变量，因此必须提前设置。
    """
    if args.data_dir:
        os.environ['SEMI_UTILS_DATA_DIR'] = str(Path(args.data_dir).expanduser())
    if args.resource_dir:
        os.environ['SEMI_UTILS_RESOURCE_DIR'] = str(Path(args.resource_dir).expanduser())
    if args.exiftool_path:
        os.environ['SEMI_UTILS_EXIFTOOL_PATH'] = str(Path(args.exiftool_path).expanduser())
    if args.log_dir:
        os.environ['SEMI_UTILS_LOG_DIR'] = str(Path(args.log_dir).expanduser())


# ==================== 样式覆盖 ====================

def _coerce_int(value: Any) -> Optional[int]:
    """尽量把值转成 int，失败时返回 None（绝不抛异常）"""
    if value is None or isinstance(value, bool):
        return None
    try:
        return int(float(value))
    except (TypeError, ValueError):
        return None


def _coerce_float(value: Any) -> Optional[float]:
    if value is None or isinstance(value, bool):
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _flag(overrides: Dict[str, Any], key: str) -> Optional[bool]:
    """读取布尔开关；缺失 / None 时返回 None（表示“不干预”）"""
    value = overrides.get(key)
    if value is None:
        return None
    return bool(value)


def _find_processors(nodes: List[dict], processor_name: str) -> List[int]:
    return [
        index for index, node in enumerate(nodes)
        if isinstance(node, dict) and node.get('processor_name') == processor_name
    ]


def _select_list(node: dict) -> Optional[List[int]]:
    """解析节点的 select（可能是 JSON 字符串或列表），解析失败返回 None"""
    raw = node.get('select')
    if raw is None:
        return None
    if isinstance(raw, (list, tuple)):
        values = []
        for item in raw:
            parsed = _coerce_int(item)
            if parsed is None:
                return None
            values.append(parsed)
        return values
    if isinstance(raw, str):
        try:
            parsed = json.loads(raw)
        except (TypeError, ValueError):
            return None
        if not isinstance(parsed, (list, tuple)):
            return None
        values = []
        for item in parsed:
            value = _coerce_int(item)
            if value is None:
                return None
            values.append(value)
        return values
    return None


def _remap_selects(nodes: List[dict], remap) -> None:
    """
    按 remap 函数重写所有节点的 select 下标

    select 的下标是 start_process 里 all_buffer 的下标：0 表示初始 buffer，
    k (>=1) 表示第 k-1 个节点的输出。因此增删节点时必须同步修正，
    否则复杂模板（含 merger / select）会索引错位甚至 IndexError。
    """
    for node in nodes:
        if not isinstance(node, dict):
            continue
        indices = _select_list(node)
        if indices is None:
            continue
        new_indices = []
        for index in indices:
            mapped = remap(index)
            if mapped is not None:
                new_indices.append(mapped)
        if not new_indices:
            # select 被删空会让 merger 拿到空 buffer：回退到初始 buffer
            new_indices = [0]
        node['select'] = json.dumps(new_indices)


def _remove_node(nodes: List[dict], index: int) -> None:
    """删除节点，并修正其它节点的 select 下标"""
    if not 0 <= index < len(nodes):
        return
    nodes.pop(index)

    def remap(value: int) -> Optional[int]:
        # 被删节点自身的输出下标为 index + 1
        if value <= index:
            return value
        if value == index + 1:
            return None
        return value - 1

    _remap_selects(nodes, remap)


def _insert_node(nodes: List[dict], index: int, node: dict) -> None:
    """插入节点，并修正已有节点的 select 下标"""
    index = max(0, min(index, len(nodes)))

    def remap(value: int) -> Optional[int]:
        return value if value <= index else value + 1

    _remap_selects(nodes, remap)
    nodes.insert(index, node)


def _remove_processors(nodes: List[dict], processor_name: str) -> None:
    index = 0
    while index < len(nodes):
        node = nodes[index]
        if isinstance(node, dict) and node.get('processor_name') == processor_name:
            _remove_node(nodes, index)
            continue
        index += 1


def _default_radius_px(img_width: int, img_height: int) -> int:
    """未显式给出半径时的默认圆角（约短边的 1.5%，至少 4px）"""
    if img_width > 0 and img_height > 0:
        return max(4, int(min(img_width, img_height) * 0.015))
    return 12


def _default_shadow_radius(img_width: int, img_height: int) -> int:
    if img_width > 0 and img_height > 0:
        return max(12, int(min(img_width, img_height) * 0.03))
    return 24


def _default_blur_radius(img_width: int, img_height: int) -> int:
    if img_width > 0 and img_height > 0:
        return max(6, int(min(img_width, img_height) * 0.04))
    return 24


def _resolve_radius_px(overrides: Dict[str, Any], img_width: int, img_height: int) -> Optional[int]:
    """根据 rounded_radius_px / rounded_radius_vh 计算圆角像素值"""
    radius_px = _coerce_int(overrides.get('rounded_radius_px'))
    if radius_px is not None:
        return max(0, radius_px)

    radius_vh = _coerce_float(overrides.get('rounded_radius_vh'))
    if radius_vh is None:
        return None
    if img_height > 0:
        return max(4, int(img_height * radius_vh / 100.0))
    return max(4, int(radius_vh))


def _apply_custom_text(nodes: List[dict], text: str) -> None:
    """把自定义文案写入最合适的文本节点，结构不符时静默跳过"""
    # 1. watermark / watermark_with_timestamp 的 left_bottom.text
    for node in nodes:
        if not isinstance(node, dict):
            continue
        if node.get('processor_name') not in ('watermark', 'watermark_with_timestamp'):
            continue
        left_bottom = node.get('left_bottom')
        if isinstance(left_bottom, dict) and 'text' in left_bottom:
            left_bottom['text'] = text
            return

    # 2. 最后一个 rich_text 节点
    for node in reversed(nodes):
        if isinstance(node, dict) and node.get('processor_name') == 'rich_text' and 'text' in node:
            node['text'] = text
            return

    # 3. 兜底：watermark 类节点的 text_segments 第一段
    for node in nodes:
        if not isinstance(node, dict):
            continue
        if node.get('processor_name') not in ('watermark', 'watermark_with_timestamp'):
            continue
        segments = node.get('text_segments')
        if isinstance(segments, list):
            for segment in segments:
                if isinstance(segment, dict) and 'text' in segment:
                    segment['text'] = text
                    return


def _append_blur_background(nodes: List[dict], img_width: int, img_height: int) -> None:
    """
    为没有 blur 节点的模板追加“模糊背景”尾巴

    做法：模糊当前管道输出作为背景，再把当前输出等比缩小后居中叠在上面。
    所有新增节点都追加在末尾、并显式写死 select 下标，因此不会影响任何
    已有节点的下标，对 7 个内置模板都安全。
    """
    if not nodes:
        return

    # select 的下标是 all_buffer 的下标：0 为初始 buffer，节点 i 的输出为 i + 1
    current_output = len(nodes)
    blur_output = len(nodes) + 1
    scaled_output = len(nodes) + 2

    _insert_node(nodes, len(nodes), {
        'processor_name': BLUR,
        'blur_radius': str(_default_blur_radius(img_width, img_height)),
    })
    _insert_node(nodes, len(nodes), {
        'processor_name': 'resize',
        'scale': 0.82,
        'select': json.dumps([current_output]),
    })
    _insert_node(nodes, len(nodes), {
        'processor_name': 'alignment',
        'select': json.dumps([blur_output, scaled_output]),
    })


def apply_style_overrides(nodes: List[dict], overrides: Optional[Dict[str, Any]] = None,
                          img_width: Optional[int] = None,
                          img_height: Optional[int] = None) -> List[dict]:
    """
    按 style_overrides 非破坏性地改写渲染后的处理器节点列表

    Args:
        nodes: 已经渲染好的处理器节点列表（JSON 解析后的结果）
        overrides: 样式开关；None / 缺失的键表示“保持模板原样”
        img_width: 图像宽度（用于把 vh 半径换算成像素、计算默认阴影半径）
        img_height: 图像高度

    Returns:
        新的节点列表（入参不会被修改）

    支持的键：
        enable_rounded_corner, rounded_radius_px, rounded_radius_vh,
        enable_shadow, enable_blur_bg, custom_text
    """
    result: List[dict] = [copy.deepcopy(node) for node in (nodes or []) if isinstance(node, dict)]
    if not result or not overrides or not isinstance(overrides, dict):
        return result

    width = _coerce_int(img_width) or 0
    height = _coerce_int(img_height) or 0
    radius_px = _resolve_radius_px(overrides, width, height)

    # ---------- 圆角 ----------
    rounded_enabled = _flag(overrides, 'enable_rounded_corner')
    if rounded_enabled is False:
        _remove_processors(result, ROUNDED_CORNER)
    elif rounded_enabled is True:
        existing = _find_processors(result, ROUNDED_CORNER)
        if existing:
            if radius_px is not None:
                for index in existing:
                    result[index]['border_radius'] = str(radius_px)
        else:
            _insert_node(result, 0, {
                'processor_name': ROUNDED_CORNER,
                'border_radius': str(radius_px if radius_px is not None
                                     else _default_radius_px(width, height)),
            })
    elif radius_px is not None:
        # 只给了半径、没有显式开关：仅更新已存在的圆角节点
        for index in _find_processors(result, ROUNDED_CORNER):
            result[index]['border_radius'] = str(radius_px)

    # ---------- 阴影 ----------
    shadow_enabled = _flag(overrides, 'enable_shadow')
    if shadow_enabled is False:
        _remove_processors(result, SHADOW)
    elif shadow_enabled is True and not _find_processors(result, SHADOW):
        rounded = _find_processors(result, ROUNDED_CORNER)
        insert_at = rounded[0] + 1 if rounded else 0
        _insert_node(result, insert_at, {
            'processor_name': SHADOW,
            'shadow_color': 'black',
            'shadow_radius': str(_default_shadow_radius(width, height)),
        })

    # ---------- 背景模糊 ----------
    blur_enabled = _flag(overrides, 'enable_blur_bg')
    blur_nodes = _find_processors(result, BLUR)
    if blur_enabled is False:
        # 不能删节点：复杂模板的 select 依赖下标。改成 0 半径的空转滤镜，
        # 保留 buffer_path，让 blur 节点直接输出未模糊的原图，后续 merger 不受影响。
        for index in blur_nodes:
            result[index]['blur_radius'] = '0'
    elif blur_enabled is True:
        if blur_nodes:
            for index in blur_nodes:
                current = _coerce_int(result[index].get('blur_radius'))
                if current is None:
                    continue
                if current <= 0:
                    result[index]['blur_radius'] = str(_default_blur_radius(width, height))
        else:
            _append_blur_background(result, width, height)

    # ---------- 自定义文案 ----------
    custom_text = overrides.get('custom_text')
    if isinstance(custom_text, str) and custom_text.strip():
        _apply_custom_text(result, custom_text.strip())

    return result


def _render_preview_cache_name(path: str, template_name: Optional[str],
                              template_content: Optional[str],
                              style_overrides: Optional[Dict[str, Any]],
                              max_size: int, quality: int) -> str:
    """预览图缓存文件名：preview_<hash>.jpg"""
    abs_path = os.path.abspath(path)
    try:
        stat = os.stat(abs_path)
        mtime_ns, size = stat.st_mtime_ns, stat.st_size
    except OSError:
        mtime_ns, size = 0, 0

    payload = {
        'path': abs_path,
        'mtime_ns': mtime_ns,
        'size': size,
        'template_name': template_name,
        'template_content': template_content,
        'style_overrides': style_overrides,
        'max_size': max_size,
        'quality': quality,
    }
    digest = hashlib.sha256(
        json.dumps(payload, ensure_ascii=False, sort_keys=True).encode('utf-8')
    ).hexdigest()
    return f'preview_{digest}.jpg'


def _relative_output_path(source_path: str, input_folder: Optional[str]) -> str:
    """
    计算输出文件的相对路径

    多文件夹 / 拖拽导入时，文件可能根本不在 input_folder 下（甚至不在同一盘符），
    此时 os.path.relpath 会返回以 '..' 开头的路径，拼到 output_folder 上会跑出输出目录。
    这种情况退化成“平铺文件名”，保证输出一定落在 output_folder 内部。
    """
    if not input_folder:
        return os.path.basename(source_path)

    try:
        relative_path = os.path.relpath(source_path, input_folder)
    except ValueError:
        # Windows 上跨盘符时 relpath 会抛 ValueError
        return os.path.basename(source_path)

    normalized = relative_path.replace('\\', '/')
    if normalized == '..' or normalized.startswith('../') or os.path.isabs(relative_path):
        return os.path.basename(source_path)
    return relative_path


def _image_size(path: str) -> tuple[int, int]:
    """尽量读取图片尺寸（只读头部），失败时返回 (0, 0)"""
    try:
        from PIL import Image
        with Image.open(path) as img:
            return img.width, img.height
    except Exception:  # pragma: no cover - 损坏文件 / 不支持的格式
        return 0, 0


# ==================== Worker ====================

class Worker:
    """NDJSON 命令处理器"""

    def __init__(self, log_dir: Optional[str] = None, log_level: Optional[str] = None):
        # 触发处理器注册 + pillow_heif 注册（processor/__init__.py 的副作用）
        import processor  # noqa: F401

        from core.configs import load_config
        from core.logger import logger, setup_logging
        from core.util import (
            convert_heic_to_jpeg_file,
            get_exif,
            get_template,
            make_thumbnail_file,
            register_heif_opener,
        )
        from processor.core import start_process

        self.logger = logger
        self.load_config = load_config
        self._get_exif = get_exif
        self._convert_heic = convert_heic_to_jpeg_file
        self._get_template = get_template
        self._start_process = start_process
        self._make_thumbnail = make_thumbnail_file
        register_heif_opener()

        setup_logging(
            log_level=log_level or 'INFO',
            log_dir=log_dir or 'logs',
            enable_console=True,
            enable_file=True,
        )

        self._cancel_events: Dict[str, threading.Event] = {}
        self._cancel_lock = threading.Lock()
        self._threads: List[threading.Thread] = []
        self._threads_lock = threading.Lock()
        self._shutdown_requested = False

    # ---------- 取消事件管理 ----------

    def _cancel_event(self, batch_id: str) -> threading.Event:
        with self._cancel_lock:
            event = self._cancel_events.get(batch_id)
            if event is None:
                event = threading.Event()
                self._cancel_events[batch_id] = event
            return event

    def _drop_cancel_event(self, batch_id: str) -> None:
        with self._cancel_lock:
            self._cancel_events.pop(batch_id, None)

    # ---------- 命令分发 ----------

    def handle(self, message: Dict[str, Any]) -> None:
        """处理一条命令（同步命令直接回写结果）"""
        cmd_id = message.get('id')
        cmd = message.get('cmd')

        try:
            if cmd == 'ping':
                emit({'id': cmd_id, 'type': 'result', 'ok': True, 'data': {'status': 'pong'}})
            elif cmd == 'get_exif':
                emit({'id': cmd_id, 'type': 'result', 'ok': True,
                      'data': {'exif': self.cmd_get_exif(message)}})
            elif cmd == 'preview_heic':
                emit({'id': cmd_id, 'type': 'result', 'ok': True,
                      'data': {'path': self.cmd_preview_heic(message)}})
            elif cmd == 'render_preview':
                emit({'id': cmd_id, 'type': 'result', 'ok': True,
                      'data': self.cmd_render_preview(message)})
            elif cmd == 'make_thumbnail':
                emit({'id': cmd_id, 'type': 'result', 'ok': True,
                      'data': self.cmd_make_thumbnail(message)})
            elif cmd == 'process_batch':
                self.cmd_process_batch(cmd_id, message)
            elif cmd == 'cancel':
                emit({'id': cmd_id, 'type': 'result', 'ok': True,
                      'data': {'cancelled': self.cmd_cancel(message)}})
            elif cmd == 'shutdown':
                # 可选：客户端可显式要求退出
                emit({'id': cmd_id, 'type': 'result', 'ok': True, 'data': {'status': 'bye'}})
                self._shutdown_requested = True
            else:
                emit({'id': cmd_id, 'type': 'error', 'ok': False,
                      'error': f'Unknown command: {cmd!r}'})
        except Exception as exc:  # 任何异常都不允许终止主循环
            self.logger.error(f'command {cmd!r} failed: {exc}\n{traceback.format_exc()}')
            emit({'id': cmd_id, 'type': 'error', 'ok': False, 'error': str(exc)})

    # ---------- 具体命令 ----------

    def cmd_get_exif(self, message: Dict[str, Any]) -> Dict[str, Any]:
        path = message.get('path')
        if not path:
            raise ValueError('get_exif requires "path"')
        if not os.path.exists(path):
            raise FileNotFoundError(f'File not found: {path}')
        return self._get_exif(path)

    def cmd_preview_heic(self, message: Dict[str, Any]) -> str:
        path = message.get('path')
        if not path:
            raise ValueError('preview_heic requires "path"')
        if not os.path.exists(path):
            raise FileNotFoundError(f'File not found: {path}')
        cache_dir = message.get('cache_dir') or str(
            Path(tempfile.gettempdir()) / PREVIEW_CACHE_DIR_NAME
        )
        max_size = int(message.get('max_size') or DEFAULT_PREVIEW_MAX_SIZE)
        return self._convert_heic(str(path), str(cache_dir), max_size=max_size)

    def cmd_make_thumbnail(self, message: Dict[str, Any]) -> Dict[str, Any]:
        """任意格式（JPG / PNG / HEIC / HEIF）生成缩略图"""
        path = message.get('path')
        if not path:
            raise ValueError('make_thumbnail requires "path"')
        if not os.path.exists(path):
            raise FileNotFoundError(f'File not found: {path}')
        cache_dir = message.get('cache_dir') or str(
            Path(tempfile.gettempdir()) / PREVIEW_CACHE_DIR_NAME
        )
        max_size = int(message.get('max_size') or DEFAULT_THUMBNAIL_MAX_SIZE)
        thumb = self._make_thumbnail(str(path), str(cache_dir), max_size=max_size)
        return {'path': thumb}

    def cmd_render_preview(self, message: Dict[str, Any]) -> Dict[str, Any]:
        """快速渲染带水印的预览图（缩小到 max_size 后跑完整管道）"""
        from PIL import Image, ImageOps

        path = message.get('path')
        if not path:
            raise ValueError('render_preview requires "path"')
        if not os.path.exists(path):
            raise FileNotFoundError(f'File not found: {path}')

        path = str(path)
        template_name = message.get('template_name')
        template_content = message.get('template_content')
        if isinstance(template_content, str) and not template_content.strip():
            template_content = None
        if not template_content and not template_name:
            raise ValueError('render_preview requires "template_name" or "template_content"')

        style_overrides = message.get('style_overrides') or None
        if style_overrides is not None and not isinstance(style_overrides, dict):
            style_overrides = None

        cache_dir = str(message.get('cache_dir') or (
            Path(tempfile.gettempdir()) / PREVIEW_CACHE_DIR_NAME
        ))
        max_size = int(message.get('max_size') or DEFAULT_RENDER_PREVIEW_MAX_SIZE)
        quality = int(message.get('quality') or 88)

        cache_path = Path(cache_dir)
        cache_path.mkdir(parents=True, exist_ok=True)
        target = cache_path / _render_preview_cache_name(
            path, template_name, template_content, style_overrides, max_size, quality
        )
        if target.exists():
            with Image.open(target) as cached:
                return {'path': str(target.resolve()), 'width': cached.width,
                        'height': cached.height}

        with Image.open(path) as opened:
            preview_img = ImageOps.exif_transpose(opened)
            preview_img.load()
        preview_img = preview_img.convert('RGB')
        preview_img.thumbnail((max_size, max_size), Image.Resampling.LANCZOS)

        # 用预览尺寸覆盖 EXIF 宽高，让 vw() / vh() 按比例算出精确值
        exif = self._get_exif(path) or {}
        exif['ImageWidth'] = str(preview_img.width)
        exif['ImageHeight'] = str(preview_img.height)

        if template_content:
            from jinja2 import Template
            from core.jinja2renders import auto_logo, vh, vw

            template = Template(template_content)
            template.globals['vh'] = vh
            template.globals['vw'] = vw
            template.globals['auto_logo'] = auto_logo
        else:
            template = self._get_template(template_name)

        context = {
            'exif': exif,
            'filename': Path(path).stem,
            'file_dir': str(Path(path).parent.absolute()).replace('\\', '/'),
            'file_path': path.replace('\\', '/'),
            'files': [path],
        }
        nodes = json.loads(template.render(context))
        nodes = apply_style_overrides(
            nodes, style_overrides, preview_img.width, preview_img.height
        )

        output = self._start_process(
            nodes,
            input_path=None,
            output_path=None,
            initial_buffer=[preview_img],
            quality=quality,
        )
        if output is None:
            raise RuntimeError('render_preview produced no image')
        if output.mode != 'RGB':
            output = output.convert('RGB')

        tmp_target = target.with_name(target.name + '.tmp')
        output.save(tmp_target, format='JPEG', quality=quality)
        os.replace(tmp_target, target)

        return {'path': str(target.resolve()), 'width': output.width,
                'height': output.height}

    def cmd_cancel(self, message: Dict[str, Any]) -> bool:
        """
        设置取消事件

        ``target_id`` 缺省时取消所有活跃批次。返回值恒为 True，表示取消请求已被接受
        （即使目标批次刚好已经结束）。
        """
        target_id = message.get('target_id')
        with self._cancel_lock:
            if target_id:
                events = [self._cancel_events.get(str(target_id))]
            else:
                events = list(self._cancel_events.values())
        for event in events:
            if event is not None:
                event.set()
        return True

    def cmd_process_batch(self, cmd_id: Any, message: Dict[str, Any]) -> None:
        batch_id = str(cmd_id)
        event = self._cancel_event(batch_id)

        thread = threading.Thread(
            target=self._run_batch,
            args=(batch_id, message, event),
            name=f'batch-{batch_id}',
            daemon=True,
        )
        with self._threads_lock:
            self._threads = [t for t in self._threads if t.is_alive()]
            self._threads.append(thread)
        thread.start()

    # ---------- 批处理 ----------

    def _run_batch(self, batch_id: str, message: Dict[str, Any],
                   cancel_event: threading.Event) -> None:
        files: List[str] = [str(f) for f in (message.get('files') or [])]
        input_folder = message.get('input_folder')
        output_folder = message.get('output_folder')
        template_name = message.get('template_name')
        override_existed = bool(message.get('override_existed', False))
        quality = message.get('quality')
        subsampling = message.get('subsampling')
        style_overrides = message.get('style_overrides') or None
        if style_overrides is not None and not isinstance(style_overrides, dict):
            style_overrides = None
        max_workers = int(message.get('max_workers') or DEFAULT_MAX_WORKERS)
        max_workers = max(1, min(max_workers, max(1, len(files))))

        total = len(files)
        counters = {'processed': 0, 'success': 0, 'skipped': 0, 'failure': 0}
        counters_lock = threading.Lock()
        cancelled = False

        emit({'id': batch_id, 'type': 'start', 'total': total})

        try:
            template = self._get_template(template_name)
        except Exception as exc:
            self.logger.error(f'batch {batch_id}: failed to load template {template_name!r}: {exc}')
            emit({'id': batch_id, 'type': 'error', 'ok': False, 'error': str(exc)})
            emit({
                'id': batch_id, 'type': 'complete', 'total': total,
                'processed': 0, 'success': 0, 'skipped': 0, 'failure': total,
                'percent': 100, 'cancelled': False,
            })
            self._drop_cancel_event(batch_id)
            return

        def record(result: Dict[str, Any]) -> None:
            with counters_lock:
                counters['processed'] += 1
                counters[result['status']] += 1
                processed = counters['processed']
                snapshot = dict(counters)

            emit({
                'id': batch_id,
                'type': 'progress',
                'total': total,
                'processed': processed,
                'success': snapshot['success'],
                'skipped': snapshot['skipped'],
                'failure': snapshot['failure'],
                'percent': int(round(processed / total * 100)) if total else 100,
                'current': result['current'],
                'status': result['status'],
                'output_path': result['output_path'],
                'error': result['error'],
            })

        if total == 0:
            emit({
                'id': batch_id, 'type': 'complete', 'total': 0,
                'processed': 0, 'success': 0, 'skipped': 0, 'failure': 0,
                'percent': 100, 'cancelled': False,
            })
            self._drop_cancel_event(batch_id)
            return

        try:
            with ThreadPoolExecutor(max_workers=max_workers) as executor:
                pending = {}
                queue = list(files)

                def submit_next() -> None:
                    if queue and not cancel_event.is_set():
                        path = queue.pop(0)
                        future = executor.submit(
                            self._process_one,
                            path, input_folder, output_folder, template,
                            override_existed, quality, subsampling, files,
                            style_overrides,
                        )
                        pending[future] = path

                for _ in range(max_workers):
                    submit_next()

                while pending:
                    done, _ = wait(list(pending.keys()), return_when=FIRST_COMPLETED)
                    for future in done:
                        pending.pop(future, None)
                        try:
                            result = future.result()
                        except Exception as exc:  # pragma: no cover - _process_one 已兜底
                            result = {
                                'current': '', 'status': 'failure',
                                'output_path': None, 'error': str(exc),
                            }
                        record(result)
                        submit_next()

                if queue:
                    # 走到这里说明被取消，剩余文件不再处理
                    cancelled = True

        except Exception as exc:  # pragma: no cover - 防御性兜底
            self.logger.error(f'batch {batch_id} crashed: {exc}\n{traceback.format_exc()}')
            emit({'id': batch_id, 'type': 'error', 'ok': False, 'error': str(exc)})
        finally:
            with counters_lock:
                snapshot = dict(counters)
            # 只有确实还有文件没处理完，才算被取消
            cancelled = cancelled or (cancel_event.is_set() and snapshot['processed'] < total)
            emit({
                'id': batch_id,
                'type': 'complete',
                'total': total,
                'processed': snapshot['processed'],
                'success': snapshot['success'],
                'skipped': snapshot['skipped'],
                'failure': snapshot['failure'],
                'percent': 100,
                'cancelled': cancelled,
            })
            self._drop_cancel_event(batch_id)

    def _process_one(self, file_path: str, input_folder: Optional[str],
                     output_folder: Optional[str], template,
                     override_existed: bool, quality: Optional[int],
                     subsampling: Optional[int], files: List[str],
                     style_overrides: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        """处理单个文件，永远返回结果字典，不抛异常"""
        source = Path(file_path)
        current = source.name
        try:
            if not source.exists():
                return {'current': current, 'status': 'failure',
                        'output_path': None, 'error': f'文件不存在: {file_path}'}

            relative_path = _relative_output_path(str(source), input_folder)

            if output_folder:
                output_path = os.path.join(output_folder, relative_path)
            else:
                output_path = str(source)

            output_dir = os.path.dirname(output_path)
            if output_dir and not os.path.exists(output_dir):
                os.makedirs(output_dir, exist_ok=True)

            if os.path.exists(output_path) and not override_existed:
                return {'current': current, 'status': 'skipped',
                        'output_path': output_path, 'error': None}

            context = {
                'exif': self._get_exif(str(source)),
                'filename': source.stem,
                'file_dir': str(source.parent.absolute()).replace('\\', '/'),
                'file_path': str(source).replace('\\', '/'),
                'files': files,
            }
            final_template = template.render(context)
            nodes = json.loads(final_template)
            if style_overrides:
                width, height = _image_size(str(source))
                nodes = apply_style_overrides(nodes, style_overrides, width, height)
            self._start_process(
                nodes,
                str(source),
                output_path=output_path,
                quality=quality,
                subsampling=subsampling,
            )
            return {'current': current, 'status': 'success',
                    'output_path': output_path, 'error': None}
        except Exception as exc:
            self.logger.error(f'处理文件失败 {file_path}: {exc}')
            return {'current': current, 'status': 'failure',
                    'output_path': None, 'error': str(exc)}

    # ---------- 生命周期 ----------

    def wait_for_batches(self, timeout: Optional[float] = None) -> None:
        with self._threads_lock:
            threads = list(self._threads)
        for thread in threads:
            thread.join(timeout)

    def serve(self) -> int:
        """主循环：逐行读取 stdin 直到 EOF"""
        self._shutdown_requested = False
        self.logger.info('semi-utils worker started (NDJSON over stdio)')

        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                message = json.loads(line)
            except json.JSONDecodeError as exc:
                emit({'id': None, 'type': 'error', 'ok': False,
                      'error': f'Invalid JSON: {exc}'})
                continue

            if not isinstance(message, dict):
                emit({'id': None, 'type': 'error', 'ok': False,
                      'error': 'Message must be a JSON object'})
                continue

            self.handle(message)
            if self._shutdown_requested:
                break

        self.wait_for_batches()
        self.logger.info('semi-utils worker stopped (EOF)')
        return 0


def main(argv: Optional[List[str]] = None) -> int:
    _configure_stdio()
    args = parse_args(argv)
    apply_environment(args)

    try:
        worker = Worker(log_dir=args.log_dir, log_level=args.log_level)
        return worker.serve()
    except KeyboardInterrupt:  # pragma: no cover
        return 130


if __name__ == '__main__':
    # PyInstaller 打包后，loguru 的 enqueue=True 会启动 multiprocessing 辅助进程，
    # 必须调用 freeze_support() 才能让子进程正确退出而不是重复解析 argv。
    multiprocessing.freeze_support()
    sys.exit(main())
