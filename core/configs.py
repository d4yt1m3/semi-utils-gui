"""
路径与配置管理

资源路径分为两类：

* 可写数据目录 (data dir)：``config.ini`` 与 ``templates/``
  由环境变量 ``SEMI_UTILS_DATA_DIR`` 控制，默认 ``./config``
* 只读资源目录 (resource dir)：``fonts/`` 与 ``logos/``
  由环境变量 ``SEMI_UTILS_RESOURCE_DIR`` 控制，默认 ``./config``

为了向后兼容，模块级别仍然导出 ``fonts_dir`` / ``logos_dir`` / ``templates_dir``，
并且 ``configure_paths()`` 会同步更新它们。新代码请使用
``get_fonts_dir()`` / ``get_logos_dir()`` / ``get_templates_dir()``，
这样运行时重新配置路径后总能拿到最新值。
"""
import configparser
import os
import sys
from pathlib import Path

try:  # Python 3.11+ 自带 tomllib，打包时无需额外收集 mypyc 二进制
    import tomllib as _toml_reader
except ModuleNotFoundError:  # pragma: no cover - 旧版本 Python 回退到 tomli
    import tomli as _toml_reader

from core import PROJECT_INFO

ENV_DATA_DIR = 'SEMI_UTILS_DATA_DIR'
ENV_RESOURCE_DIR = 'SEMI_UTILS_RESOURCE_DIR'

DEFAULT_DIR_NAME = 'config'


def _base_dir() -> Path:
    """程序运行基准目录（打包后为可执行文件所在目录）"""
    if getattr(sys, 'frozen', False):
        return Path(sys.executable).resolve().parent
    return Path('.')


def _bundle_dir() -> Path | None:
    """PyInstaller onefile 的临时解压目录（未打包时为 None）"""
    meipass = getattr(sys, '_MEIPASS', None)
    if getattr(sys, 'frozen', False) and meipass:
        return Path(meipass)
    return None


def _default_dir() -> Path:
    """
    默认配置目录：优先使用可执行文件旁的 ./config，
    打包环境下退回到 PyInstaller 的解压目录（只读资源）
    """
    candidate = _base_dir() / DEFAULT_DIR_NAME
    if candidate.is_dir():
        return candidate
    bundle = _bundle_dir()
    if bundle is not None and (bundle / DEFAULT_DIR_NAME).is_dir():
        return bundle / DEFAULT_DIR_NAME
    return candidate


def _env_path(env_name: str, default: Path) -> Path:
    value = os.environ.get(env_name)
    if value:
        return Path(value).expanduser()
    return default


# 当前生效的路径（可通过 configure_paths / 环境变量修改）
_data_dir: Path = _env_path(ENV_DATA_DIR, _default_dir())
_resource_dir: Path = _env_path(ENV_RESOURCE_DIR, _default_dir())


def get_data_dir() -> Path:
    """可写数据目录（config.ini / templates/）"""
    return _data_dir


def get_resource_dir() -> Path:
    """只读资源目录（fonts/ / logos/）"""
    return _resource_dir


def get_config_path() -> Path:
    """config.ini 的完整路径"""
    return get_data_dir() / 'config.ini'


def get_templates_dir() -> Path:
    """模板目录"""
    return get_data_dir() / 'templates'


def get_fonts_dir() -> Path:
    """字体目录"""
    return get_resource_dir() / 'fonts'


def get_logos_dir() -> Path:
    """Logo 目录"""
    return get_resource_dir() / 'logos'


def configure_paths(data_dir=None, resource_dir=None) -> None:
    """
    运行时重新配置资源路径

    Args:
        data_dir: 可写数据目录（config.ini / templates/），None 表示保持不变
        resource_dir: 只读资源目录（fonts/ / logos/），None 表示保持不变

    同时更新模块级别的 ``fonts_dir`` / ``logos_dir`` / ``templates_dir``，
    以兼容 ``from core.configs import fonts_dir`` 这类既有导入方式。
    """
    global _data_dir, _resource_dir, fonts_dir, logos_dir, templates_dir

    if data_dir is not None:
        _data_dir = Path(data_dir).expanduser()
    if resource_dir is not None:
        _resource_dir = Path(resource_dir).expanduser()

    fonts_dir = get_fonts_dir()
    logos_dir = get_logos_dir()
    templates_dir = get_templates_dir()


# 向后兼容的模块级路径
fonts_dir = get_fonts_dir()
logos_dir = get_logos_dir()
templates_dir = get_templates_dir()


def load_config() -> configparser.ConfigParser:
    """读取 config.ini（UTF-8）"""
    config = configparser.ConfigParser()
    config.read(get_config_path(), encoding='utf-8')
    return config


def load_project_info():
    """读取 pyproject.toml 中的项目信息（打包后缺失时返回兼容的默认值）"""
    candidates = [Path(PROJECT_INFO), _base_dir() / PROJECT_INFO]
    bundle = _bundle_dir()
    if bundle is not None:
        candidates.append(bundle / PROJECT_INFO)

    for candidate in candidates:
        if candidate.exists():
            with open(candidate, "rb") as f:  # 注意：tomllib 需要以二进制模式（"rb"）打开文件
                return _toml_reader.load(f)

    return {'project': {'name': 'semi-photo-utils', 'version': '0.0.0'}}
