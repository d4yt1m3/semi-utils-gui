import hashlib
import io
import json
import os
import platform
import re
import shutil
import subprocess
import time
from functools import wraps
from pathlib import Path

from PIL import Image, ImageOps
from jinja2 import Template

from core.configs import get_templates_dir
from core.jinja2renders import vh, vw, auto_logo
from core.logger import logger

ENV_EXIFTOOL_PATH = 'SEMI_UTILS_EXIFTOOL_PATH'

# 缩略图合成透明像素时使用的深色中性背景（与深色 UI 主题一致）
THUMBNAIL_BACKGROUND = (24, 24, 27, 255)


def _default_exiftool_names() -> list[str]:
    if platform.system() == 'Windows':
        return ['exiftool.exe']
    return ['exiftool']


def get_exiftool_path() -> Path | None:
    """
    动态解析 exiftool 可执行文件路径

    查找顺序：
      1. 环境变量 SEMI_UTILS_EXIFTOOL_PATH
      2. <resource_dir>/../exiftool/exiftool(.exe)
      3. ./exiftool/exiftool(.exe)
      4. PATH 中的 exiftool

    Returns:
        exiftool 路径，找不到时返回 None
    """
    names = _default_exiftool_names()

    env_path = os.environ.get(ENV_EXIFTOOL_PATH)
    if env_path:
        candidate = Path(env_path).expanduser()
        if candidate.exists():
            return candidate
        logger.warning(f'get_exiftool_path: SEMI_UTILS_EXIFTOOL_PATH 不存在: {candidate}')

    try:
        # 延迟导入，避免循环依赖
        from core.configs import get_resource_dir
        resource_parent = get_resource_dir().parent
    except Exception:  # pragma: no cover - 极端情况下的保护
        resource_parent = Path('.')

    candidates = [resource_parent / 'exiftool' / name for name in names]
    candidates += [Path('./exiftool') / name for name in names]

    for candidate in candidates:
        if candidate.exists():
            return candidate

    found = shutil.which('exiftool')
    if found:
        return Path(found)

    return None


# 向后兼容：模块导入时解析一次
EXIFTOOL_PATH = get_exiftool_path() or Path('./exiftool/exiftool')

# Windows 下 exiftool 输出为 GBK，其余平台为 UTF-8
ENCODING = 'gbk' if platform.system() == 'Windows' else 'utf-8'


def get_exif(path) -> dict:
    """
    获取exif信息
    :param path: 照片路径
    :return: exif信息
    """
    exif_dict = {}
    exiftool_path = get_exiftool_path() or EXIFTOOL_PATH
    try:
        output_bytes = subprocess.check_output([str(exiftool_path), '-d', '%Y-%m-%d %H:%M:%S%3f%z', path])
        output = output_bytes.decode('utf-8', errors='ignore')

        lines = output.splitlines()
        utf8_lines = [line for line in lines]

        for line in utf8_lines:
            # 将每一行按冒号分隔成键值对
            kv_pair = line.split(':')
            if len(kv_pair) < 2:
                continue
            key = kv_pair[0].strip()
            value = ':'.join(kv_pair[1:]).strip()
            # 将键中的空格移除
            key = re.sub(r'\s+', '', key)
            key = re.sub(r'/', '', key)
            # 将键值对添加到字典中
            exif_dict[key] = value
        for key, value in exif_dict.items():
            # 过滤非 ASCII 字符
            value_clean = ''.join(c for c in value if ord(c) < 128)
            # 将处理后的值更新到 exif_dict 中
            exif_dict[key] = value_clean
    except Exception as e:
        logger.error(f'get_exif error: {path} : {e}')

    return exif_dict


def list_files(path: str, suffixes: set[str], depth: int = 0, max_depth: int = 20):
    """
    使用 pathlib 实现的版本

    Args:
        path: 要扫描的路径
        suffixes: 支持的文件后缀
        depth: 当前递归深度（内部使用）
        max_depth: 最大递归深度，防止无限递归
    """
    result = []
    root = Path(path).resolve()

    if not root.exists():
        return result

    # 防止递归过深
    if depth > max_depth:
        logger.warning(f"list_files: 达到最大递归深度 {max_depth}，跳过 {path}")
        return result

    try:
        # 分离文件夹和文件，分别排序
        items = list(root.iterdir())
        dirs = sorted([i for i in items if i.is_dir()], key=lambda x: x.name.lower(), reverse=True)
        files = sorted([i for i in items if i.is_file()], key=lambda x: (x.stat().st_mtime, x.name.lower()),
                       reverse=True)

        # 先处理文件夹
        for item in dirs:
            if item.name.startswith('.'):
                continue
            # 跳过符号链接，避免无限递归
            if item.is_symlink():
                continue
            children = list_files(str(item), suffixes, depth + 1, max_depth)
            if children:
                result.append({
                    'label': item.name,
                    'value': str(item),
                    'children': children,
                })

        # 再处理文件
        for item in files:
            if item.name.startswith('.'):
                continue
            if item.suffix.lower() in suffixes:
                result.append({
                    'label': item.name,
                    'value': str(item),
                    'is_file': True
                })

    except PermissionError:
        logger.debug(f"list_files: 权限不足，跳过 {path}")
    except Exception as e:
        logger.error(f"list_files: 扫描失败 {path}: {e}")

    return result


def log_rt(func):
    @wraps(func)
    def wrapper(*args, **kwargs):
        start_time = time.time()  # 记录开始时间
        result = func(*args, **kwargs)  # 调用被装饰的函数
        end_time = time.time()  # 记录结束时间
        elapsed_time = (end_time - start_time) * 1000  # 计算运行时间

        logger.debug(f"[monitor]api#{func.__name__} cost {elapsed_time:.2f}ms")
        return result

    return wrapper


def convert_heic_to_jpeg(path: str, quality: int = 90) -> io.BytesIO:
    """转换 HEIC 为 JPEG 字节流"""
    with Image.open(path) as img:
        if img.mode in ('RGBA', 'P', 'LA'):
            img = img.convert('RGB')

        buffer = io.BytesIO()
        img.save(buffer, format='JPEG', quality=quality)
        buffer.seek(0)
        return buffer


def _heic_cache_name(path: str, max_size: int) -> str:
    """根据文件路径、mtime、大小与目标尺寸计算缓存文件名"""
    abs_path = os.path.abspath(path)
    try:
        stat = os.stat(abs_path)
        mtime_ns, size = stat.st_mtime_ns, stat.st_size
    except OSError:
        mtime_ns, size = 0, 0
    digest = hashlib.sha256(
        f'{abs_path}|{mtime_ns}|{size}|{max_size}'.encode('utf-8')
    ).hexdigest()
    return f'{digest}.jpg'


def register_heif_opener() -> None:
    """注册 pillow_heif 的 HEIC/HEIF 打开器（缺少可选依赖时静默降级）"""
    try:
        import pillow_heif
        pillow_heif.register_heif_opener()
    except Exception as e:  # pragma: no cover - 缺少可选依赖时降级
        logger.debug(f'pillow_heif 不可用: {e}')


def _flatten_to_rgb(img: Image.Image) -> Image.Image:
    """把任意模式的图片转换为 RGB（带 alpha 的图会合成到深色中性背景上）"""
    if img.mode == 'RGB':
        return img

    if img.mode in ('RGBA', 'LA', 'PA') or (img.mode == 'P' and 'transparency' in img.info):
        rgba = img.convert('RGBA')
        background = Image.new('RGBA', rgba.size, THUMBNAIL_BACKGROUND)
        background.alpha_composite(rgba)
        return background.convert('RGB')

    return img.convert('RGB')


def _thumbnail_cache_name(path: str, max_size: int) -> str:
    """缩略图缓存文件名：thumb_<hash>.jpg（哈希基于 abs_path/mtime/size/max_size）"""
    abs_path = os.path.abspath(path)
    try:
        stat = os.stat(abs_path)
        mtime_ns, size = stat.st_mtime_ns, stat.st_size
    except OSError:
        mtime_ns, size = 0, 0
    digest = hashlib.sha256(
        f'{abs_path}|{mtime_ns}|{size}|{max_size}|thumb'.encode('utf-8')
    ).hexdigest()
    return f'thumb_{digest}.jpg'


def make_thumbnail_file(path: str, cache_dir: str, max_size: int = 320,
                        quality: int = 82) -> str:
    """
    为任意 Pillow 可读图片（JPG / JPEG / PNG / HEIC / HEIF …）生成缩略图并返回绝对路径

    缓存键为 (绝对路径, mtime_ns, size, max_size, "thumb") 的 SHA-256，
    因此同一张图重复调用只会解码一次。

    Args:
        path: 源图片路径
        cache_dir: 缓存目录（不存在时会自动创建）
        max_size: 长边最大像素
        quality: JPEG 质量

    Returns:
        缩略图 JPEG 的绝对路径
    """
    register_heif_opener()

    cache_path = Path(cache_dir)
    cache_path.mkdir(parents=True, exist_ok=True)

    target = cache_path / _thumbnail_cache_name(path, max_size)
    if target.exists():
        return str(target.resolve())

    with Image.open(path) as img:
        img = ImageOps.exif_transpose(img)
        img = _flatten_to_rgb(img)
        # thumbnail() 保持比例，并且只会缩小不会放大
        img.thumbnail((max_size, max_size), Image.Resampling.LANCZOS)
        img.save(target, format='JPEG', quality=quality)

    return str(target.resolve())


def convert_heic_to_jpeg_file(path: str, cache_dir: str, max_size: int = 1600,
                              quality: int = 88) -> str:
    """
    将 HEIC（或任意 Pillow 可读图片）转换为磁盘上的 JPEG 文件，并返回绝对路径

    结果按 (绝对路径, mtime_ns, size, max_size) 的 SHA-256 缓存，已存在则直接复用。

    Args:
        path: 源图片路径
        cache_dir: 缓存目录（不存在时会自动创建）
        max_size: 长边最大像素，超过则等比缩小
        quality: JPEG 质量

    Returns:
        生成的 JPEG 文件绝对路径
    """
    try:
        import pillow_heif
        pillow_heif.register_heif_opener()
    except Exception as e:  # pragma: no cover - 缺少可选依赖时降级
        logger.debug(f'convert_heic_to_jpeg_file: pillow_heif 不可用: {e}')

    cache_path = Path(cache_dir)
    cache_path.mkdir(parents=True, exist_ok=True)

    target = cache_path / _heic_cache_name(path, max_size)
    if target.exists():
        return str(target.resolve())

    with Image.open(path) as img:
        img = ImageOps.exif_transpose(img)
        if max(img.size) > max_size:
            img.thumbnail((max_size, max_size), Image.Resampling.LANCZOS)
        if img.mode != 'RGB':
            img = img.convert('RGB')
        img.save(target, format='JPEG', quality=quality)

    return str(target.resolve())


# ==================== 模板管理相关方法 ====================

def get_template_path(template_name: str) -> Path:
    """
    获取模板文件的完整路径

    Args:
        template_name: 模板名称（不含扩展名），如 "standard1"

    Returns:
        模板文件的完整 Path 对象
    """
    return get_templates_dir() / f"{template_name}.json"


def get_template(template_name: str) -> Template:
    """
    读取并解析模板文件为 Jinja2 Template 对象

    Args:
        template_name: 模板名称（不含扩展名），如 "standard1"

    Returns:
        Jinja2 Template 对象，已注册 vh, vw, auto_logo 全局函数
    """
    template_path = get_template_path(template_name)
    with open(template_path, encoding='utf-8') as f:
        template_str = f.read()
    template = Template(template_str)
    template.globals['vh'] = vh
    template.globals['vw'] = vw
    template.globals['auto_logo'] = auto_logo
    return template


def get_template_content(template_name: str) -> str:
    """
    获取模板文件的内容（原始字符串）

    Args:
        template_name: 模板名称（不含扩展名），如 "standard1"

    Returns:
        模板文件的原始内容字符串
    """
    template_path = get_template_path(template_name)
    with open(template_path, encoding='utf-8') as f:
        return f.read()


def save_template(template_name: str, content: str) -> None:
    """
    保存模板文件

    Args:
        template_name: 模板名称（不含扩展名），如 "standard1"
        content: 模板内容（JSON 字符串）
    """
    template_path = get_template_path(template_name)
    # 确保目录存在
    template_path.parent.mkdir(parents=True, exist_ok=True)
    with open(template_path, 'w', encoding='utf-8') as f:
        f.write(content)


def create_template(template_name: str, content: str = '[]') -> None:
    """
    创建新的模板文件

    Args:
        template_name: 模板名称（不含扩展名），如 "my_template"
        content: 模板内容（JSON 字符串），默认为空数组 '[]'

    Raises:
        FileExistsError: 如果模板文件已存在
    """
    template_path = get_template_path(template_name)
    if template_path.exists():
        raise FileExistsError(f"模板 '{template_name}' 已存在")
    save_template(template_name, content)


def list_templates() -> list[str]:
    """
    列出所有可用的模板名称

    Returns:
        模板名称列表（不含扩展名）
    """
    templates_dir = get_templates_dir()
    if not templates_dir.exists():
        return []
    return [f.stem for f in templates_dir.glob('*.json')]
