"""
worker.py 的端到端测试

所有测试都通过 stdin/stdout 管道与 worker.py 子进程通信，验证 NDJSON 协议：

* stdout 只能包含合法的 JSON 行（日志必须走 stderr）
* ping / get_exif / preview_heic / process_batch / cancel 命令的返回结构
* process_batch 的 start -> progress -> complete 事件序列
* override_existed=False 时第二次运行全部 skipped
"""
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
WORKER = ROOT / 'worker.py'
STANDARD_IMAGE = ROOT / 'static' / 'standard1.jpeg'
TEMPLATE_NAME = '标准水印'

# 让测试进程也能 import core.* / processor.*
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

pytestmark = pytest.mark.skipif(
    not STANDARD_IMAGE.exists(), reason='static/standard1.jpeg 不存在'
)


class WorkerProcess:
    """以子进程方式驱动 worker.py 的小型客户端"""

    def __init__(self, tmp_path: Path):
        env = os.environ.copy()
        env['PYTHONUNBUFFERED'] = '1'
        env['PYTHONIOENCODING'] = 'utf-8'
        # 确保子进程用仓库根目录作为工作目录，从而找到 config/
        self.process = subprocess.Popen(
            [
                sys.executable, str(WORKER),
                '--data-dir', str(ROOT / 'config'),
                '--resource-dir', str(ROOT / 'config'),
                '--log-dir', str(tmp_path / 'logs'),
            ],
            cwd=str(ROOT),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            text=True,
            encoding='utf-8',
            bufsize=1,
        )
        self._raw_lines: list[str] = []
        self._stderr_lines: list[str] = []
        self._lock = threading.Lock()
        self._stderr_thread = threading.Thread(
            target=self._drain_stderr, name='worker-stderr', daemon=True
        )
        self._stderr_thread.start()

    def _drain_stderr(self) -> None:
        assert self.process.stderr is not None
        for line in self.process.stderr:
            with self._lock:
                self._stderr_lines.append(line)

    def send(self, payload: dict) -> None:
        assert self.process.stdin is not None
        self.process.stdin.write(json.dumps(payload, ensure_ascii=False) + '\n')
        self.process.stdin.flush()

    def read_message(self, timeout: float = 120.0) -> dict:
        """读取一行并解析为 JSON（超时则失败）"""
        assert self.process.stdout is not None
        result: dict = {}

        def _read() -> None:
            line = self.process.stdout.readline()
            result['line'] = line

        thread = threading.Thread(target=_read, daemon=True)
        thread.start()
        thread.join(timeout)
        assert not thread.is_alive(), 'worker 在超时前没有返回任何 NDJSON 行'

        line = result['line']
        assert line, f'worker 意外关闭了 stdout；stderr:\n{self.stderr_text()}'
        self._raw_lines.append(line)
        try:
            return json.loads(line)
        except json.JSONDecodeError as exc:  # pragma: no cover - 断言信息更清晰
            raise AssertionError(f'stdout 出现非 JSON 行: {line!r} ({exc})') from exc

    def request(self, payload: dict, timeout: float = 120.0) -> dict:
        self.send(payload)
        return self.read_message(timeout)

    def wait_for(self, msg_type: str, msg_id: str | None = None,
                 timeout: float = 180.0) -> dict:
        """持续读取直到出现指定 type（以及可选 id）的消息"""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            message = self.read_message(timeout=max(1.0, deadline - time.monotonic()))
            if message.get('type') == msg_type and (
                msg_id is None or str(message.get('id')) == str(msg_id)
            ):
                return message
        raise AssertionError(f'未等到 type={msg_type} id={msg_id}')

    def stderr_text(self) -> str:
        with self._lock:
            return ''.join(self._stderr_lines)

    def raw_stdout_lines(self) -> list[str]:
        return list(self._raw_lines)

    def close(self) -> None:
        try:
            if self.process.stdin and not self.process.stdin.closed:
                self.process.stdin.close()
        except Exception:
            pass
        try:
            self.process.wait(timeout=30)
        except subprocess.TimeoutExpired:  # pragma: no cover
            self.process.kill()
            self.process.wait(timeout=10)
        self._stderr_thread.join(timeout=5)


@pytest.fixture()
def worker(tmp_path):
    client = WorkerProcess(tmp_path)
    try:
        yield client
    finally:
        client.close()


# ==================== ping ====================

def test_ping_returns_valid_ndjson(worker):
    response = worker.request({'id': 'ping-1', 'cmd': 'ping'})

    assert response['id'] == 'ping-1'
    assert response['type'] == 'result'
    assert response['ok'] is True
    assert response['data'] == {'status': 'pong'}

    # stdout 中不能出现任何非 JSON 行
    for line in worker.raw_stdout_lines():
        assert line.strip(), 'stdout 出现空行'
        json.loads(line)


def test_multiple_pings_stay_clean(worker):
    for i in range(5):
        response = worker.request({'id': f'ping-{i}', 'cmd': 'ping'})
        assert response['data']['status'] == 'pong'

    for line in worker.raw_stdout_lines():
        json.loads(line)


def test_unknown_command_returns_error_without_crashing(worker):
    response = worker.request({'id': 'bad-1', 'cmd': 'not_a_real_command'})
    assert response['type'] == 'error'
    assert response['ok'] is False
    assert 'not_a_real_command' in response['error']

    # 进程仍然可用
    assert worker.request({'id': 'ping-after-error', 'cmd': 'ping'})['ok'] is True


# ==================== get_exif ====================

def test_get_exif_on_real_image(worker):
    response = worker.request(
        {'id': 'exif-1', 'cmd': 'get_exif', 'path': str(STANDARD_IMAGE)}
    )

    assert response['type'] == 'result'
    assert response['ok'] is True
    exif = response['data']['exif']
    assert isinstance(exif, dict)
    assert exif, 'exif 不应为空（需要 exiftool 可用）'
    assert 'ImageWidth' in exif or 'FileType' in exif


def test_get_exif_missing_file_returns_error(worker):
    response = worker.request(
        {'id': 'exif-2', 'cmd': 'get_exif', 'path': str(ROOT / 'static' / 'nope.jpg')}
    )
    assert response['type'] == 'error'
    assert response['ok'] is False


# ==================== preview_heic ====================

def test_preview_heic_converts_and_caches(worker, tmp_path):
    """用普通 JPEG 走同一路径验证缓存与缩放逻辑"""
    cache_dir = tmp_path / 'preview-cache'
    payload = {
        'id': 'preview-1',
        'cmd': 'preview_heic',
        'path': str(STANDARD_IMAGE),
        'cache_dir': str(cache_dir),
        'max_size': 400,
    }
    response = worker.request(payload)
    assert response['type'] == 'result'
    assert response['ok'] is True

    jpeg_path = Path(response['data']['path'])
    assert jpeg_path.is_absolute()
    assert jpeg_path.exists()
    assert jpeg_path.suffix == '.jpg'
    assert jpeg_path.parent == cache_dir.resolve()

    with Image.open(jpeg_path) as img:
        assert max(img.size) <= 400

    # 第二次调用应命中缓存（返回同一路径）
    again = worker.request({**payload, 'id': 'preview-2'})
    assert again['data']['path'] == response['data']['path']


# ==================== process_batch ====================

def _make_batch_dirs(tmp_path: Path) -> tuple[Path, Path, list[str]]:
    input_dir = tmp_path / 'input'
    output_dir = tmp_path / 'output'
    (input_dir / 'nested').mkdir(parents=True)
    output_dir.mkdir()

    first = input_dir / 'standard1.jpeg'
    shutil.copyfile(STANDARD_IMAGE, first)
    second = input_dir / 'nested' / 'standard1_copy.jpeg'
    shutil.copyfile(STANDARD_IMAGE, second)

    return input_dir, output_dir, [str(first), str(second)]


def test_process_batch_emits_start_progress_complete(worker, tmp_path):
    input_dir, output_dir, files = _make_batch_dirs(tmp_path)

    worker.send({
        'id': 'batch-1',
        'cmd': 'process_batch',
        'files': files,
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': TEMPLATE_NAME,
        'override_existed': False,
        'quality': 90,
        'subsampling': 2,
        'max_workers': 2,
    })

    start = worker.wait_for('start', 'batch-1')
    assert start['total'] == len(files)

    progresses = []
    while True:
        message = worker.read_message()
        assert str(message.get('id')) == 'batch-1', message
        if message['type'] == 'progress':
            progresses.append(message)
            continue
        if message['type'] == 'complete':
            complete = message
            break
        raise AssertionError(f'未预期的事件: {message}')

    assert len(progresses) == len(files)
    assert [p['processed'] for p in progresses] == [1, 2]
    assert progresses[-1]['percent'] == 100
    for progress in progresses:
        assert progress['status'] == 'success'
        assert progress['total'] == len(files)
        assert progress['success'] + progress['skipped'] + progress['failure'] == progress['processed']
        assert progress['current']

    assert complete['type'] == 'complete'
    assert complete['total'] == len(files)
    assert complete['processed'] == len(files)
    assert complete['success'] == len(files)
    assert complete['skipped'] == 0
    assert complete['failure'] == 0
    assert complete['percent'] == 100
    assert complete['cancelled'] is False

    # 输出文件存在、可被 Pillow 读取，且保留相对目录结构
    for source in files:
        relative = os.path.relpath(source, input_dir)
        output_path = output_dir / relative
        assert output_path.exists(), f'缺少输出文件: {output_path}'
        with Image.open(output_path) as img:
            img.verify()
        with Image.open(output_path) as img:
            assert img.width > 0 and img.height > 0

    # stdout 全部是合法 JSON
    for line in worker.raw_stdout_lines():
        json.loads(line)


def test_process_batch_skips_existing_output(worker, tmp_path):
    input_dir, output_dir, files = _make_batch_dirs(tmp_path)

    base_payload = {
        'cmd': 'process_batch',
        'files': files,
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': TEMPLATE_NAME,
        'override_existed': False,
        'quality': 90,
        'subsampling': 2,
        'max_workers': 2,
    }

    first = worker.request({**base_payload, 'id': 'batch-first'})
    assert first['type'] == 'start'
    complete_first = worker.wait_for('complete', 'batch-first')
    assert complete_first['success'] == len(files)
    assert complete_first['skipped'] == 0

    worker.send({**base_payload, 'id': 'batch-second'})
    assert worker.wait_for('start', 'batch-second')['total'] == len(files)
    complete_second = worker.wait_for('complete', 'batch-second')

    assert complete_second['processed'] == len(files)
    assert complete_second['skipped'] == len(files)
    assert complete_second['success'] == 0
    assert complete_second['failure'] == 0


def test_process_batch_missing_template_reports_error(worker, tmp_path):
    input_dir, output_dir, files = _make_batch_dirs(tmp_path)

    worker.send({
        'id': 'batch-bad-template',
        'cmd': 'process_batch',
        'files': files,
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': '__does_not_exist__',
        'override_existed': True,
    })

    start = worker.wait_for('start', 'batch-bad-template')
    assert start['total'] == len(files)

    message = worker.read_message()
    assert message['type'] == 'error'
    assert message['ok'] is False

    complete = worker.wait_for('complete', 'batch-bad-template')
    assert complete['failure'] == len(files)
    assert complete['processed'] == 0

    # 主循环仍然存活
    assert worker.request({'id': 'ping-after-batch', 'cmd': 'ping'})['ok'] is True


# ==================== cancel ====================

def test_cancel_without_active_batch_responds_cleanly(worker):
    response = worker.request({'id': 'cancel-1', 'cmd': 'cancel'})
    assert response['type'] == 'result'
    assert response['ok'] is True
    assert response['data'] == {'cancelled': True}

    # 进程依然可用
    assert worker.request({'id': 'ping-after-cancel', 'cmd': 'ping'})['ok'] is True


def test_cancel_targets_running_batch(worker, tmp_path):
    input_dir = tmp_path / 'input'
    output_dir = tmp_path / 'output'
    input_dir.mkdir()
    output_dir.mkdir()

    files = []
    for i in range(6):
        target = input_dir / f'img_{i}.jpeg'
        shutil.copyfile(STANDARD_IMAGE, target)
        files.append(str(target))

    worker.send({
        'id': 'batch-cancel',
        'cmd': 'process_batch',
        'files': files,
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': TEMPLATE_NAME,
        'override_existed': True,
        'max_workers': 1,
    })

    start = worker.wait_for('start', 'batch-cancel')
    assert start['total'] == len(files)

    # 至少收到一个 progress，确保批次已真正开始
    progress = worker.read_message()
    assert progress['type'] == 'progress'

    cancel = worker.request({'id': 'cancel-batch', 'cmd': 'cancel',
                             'target_id': 'batch-cancel'})
    assert cancel['type'] == 'result'
    assert cancel['data'] == {'cancelled': True}

    complete = worker.wait_for('complete', 'batch-cancel')
    assert complete['cancelled'] is True
    assert complete['processed'] < len(files)


def test_worker_exits_cleanly_on_eof(tmp_path):
    client = WorkerProcess(tmp_path)
    try:
        assert client.request({'id': '1', 'cmd': 'ping'})['ok'] is True
    finally:
        client.close()

    assert client.process.returncode == 0
    for line in client.raw_stdout_lines():
        json.loads(line)


# ==================== 路径与配置辅助函数 ====================

@pytest.fixture()
def restore_paths():
    """恢复 core.configs 的全局路径状态"""
    from core import configs

    data_dir, resource_dir = configs.get_data_dir(), configs.get_resource_dir()
    fonts, logos, templates = configs.fonts_dir, configs.logos_dir, configs.templates_dir
    try:
        yield configs
    finally:
        configs.configure_paths(data_dir=data_dir, resource_dir=resource_dir)
        configs.fonts_dir, configs.logos_dir, configs.templates_dir = fonts, logos, templates


def test_configure_paths_updates_getters_and_module_level(restore_paths, tmp_path):
    configs = restore_paths
    data_dir = tmp_path / 'data'
    resource_dir = tmp_path / 'resources'

    configs.configure_paths(data_dir=data_dir, resource_dir=resource_dir)

    assert configs.get_data_dir() == data_dir
    assert configs.get_config_path() == data_dir / 'config.ini'
    assert configs.get_templates_dir() == data_dir / 'templates'
    assert configs.get_fonts_dir() == resource_dir / 'fonts'
    assert configs.get_logos_dir() == resource_dir / 'logos'

    # 向后兼容的模块级变量必须同步更新
    assert configs.fonts_dir == resource_dir / 'fonts'
    assert configs.logos_dir == resource_dir / 'logos'
    assert configs.templates_dir == data_dir / 'templates'

    # 使用方（generators / jinja2renders）也应看到新路径
    from core.jinja2renders import auto_logo
    assert auto_logo is not None
    from processor.generators import load_font
    assert load_font is not None


def test_configure_paths_drives_template_lookup(restore_paths, tmp_path):
    configs = restore_paths
    from core.util import get_template_path, list_templates

    data_dir = tmp_path / 'data'
    templates = data_dir / 'templates'
    templates.mkdir(parents=True)
    (templates / 'demo.json').write_text('[]', encoding='utf-8')

    configs.configure_paths(data_dir=data_dir, resource_dir=tmp_path / 'res')

    assert get_template_path('demo') == templates / 'demo.json'
    assert list_templates() == ['demo']


def test_convert_heic_to_jpeg_file_uses_cache(tmp_path):
    from core.util import convert_heic_to_jpeg_file

    cache_dir = tmp_path / 'cache'
    first = convert_heic_to_jpeg_file(str(STANDARD_IMAGE), str(cache_dir), max_size=320)

    first_path = Path(first)
    assert first_path.is_absolute()
    assert first_path.exists()
    assert first_path.parent == cache_dir.resolve()
    with Image.open(first_path) as img:
        assert max(img.size) <= 320

    mtime_before = first_path.stat().st_mtime_ns
    second = convert_heic_to_jpeg_file(str(STANDARD_IMAGE), str(cache_dir), max_size=320)
    assert second == first
    assert first_path.stat().st_mtime_ns == mtime_before  # 命中缓存，没有重写

    # 不同的 max_size 产生不同的缓存键
    other = convert_heic_to_jpeg_file(str(STANDARD_IMAGE), str(cache_dir), max_size=640)
    assert other != first


def test_exiftool_path_resolution(monkeypatch, tmp_path):
    from core import util

    fake = tmp_path / 'exiftool'
    fake.write_text('#!/bin/sh\n', encoding='utf-8')
    fake.chmod(0o755)
    monkeypatch.setenv('SEMI_UTILS_EXIFTOOL_PATH', str(fake))
    assert util.get_exiftool_path() == fake

    # 环境变量指向不存在的路径时回退到自动查找
    monkeypatch.setenv('SEMI_UTILS_EXIFTOOL_PATH', str(tmp_path / 'missing'))
    resolved = util.get_exiftool_path()
    assert resolved is None or resolved.exists()


def test_start_process_falls_back_to_config_quality(tmp_path):
    """quality / subsampling 为 None 时应读取 config.ini，不抛异常"""
    from core.configs import load_config
    from core.util import get_template
    from processor.core import start_process

    config = load_config()
    output = tmp_path / 'out.jpeg'
    template = get_template(TEMPLATE_NAME)
    context = {
        'exif': {},
        'filename': 'x',
        'file_dir': str(STANDARD_IMAGE.parent),
        'file_path': str(STANDARD_IMAGE),
        'files': [str(STANDARD_IMAGE)],
    }
    start_process(
        json.loads(template.render(context)),
        str(STANDARD_IMAGE),
        output_path=str(output),
        quality=None,
        subsampling=None,
    )
    assert output.exists()
    assert config.getint('DEFAULT', 'quality', fallback=90) > 0
    with Image.open(output) as img:
        img.verify()


# ==================== make_thumbnail ====================

def test_make_thumbnail_scales_and_caches(worker, tmp_path):
    cache_dir = tmp_path / 'thumb-cache'
    payload = {
        'id': 'thumb-1',
        'cmd': 'make_thumbnail',
        'path': str(STANDARD_IMAGE),
        'cache_dir': str(cache_dir),
        'max_size': 320,
    }

    response = worker.request(payload)
    assert response['type'] == 'result'
    assert response['ok'] is True

    thumb_path = Path(response['data']['path'])
    assert thumb_path.is_absolute()
    assert thumb_path.exists()
    assert thumb_path.suffix == '.jpg'
    assert thumb_path.parent == cache_dir.resolve()
    assert thumb_path.name.startswith('thumb_')

    with Image.open(thumb_path) as img:
        assert img.format == 'JPEG'
        assert img.mode == 'RGB'
        assert max(img.size) <= 320

    mtime_before = thumb_path.stat().st_mtime_ns

    # 第二次调用命中缓存：同一路径、不重写文件
    again = worker.request({**payload, 'id': 'thumb-2'})
    assert again['data']['path'] == response['data']['path']
    assert thumb_path.stat().st_mtime_ns == mtime_before

    # 不同的 max_size 使用不同的缓存键
    smaller = worker.request({**payload, 'id': 'thumb-3', 'max_size': 96})
    assert smaller['data']['path'] != response['data']['path']
    with Image.open(smaller['data']['path']) as img:
        assert max(img.size) <= 96


def test_make_thumbnail_missing_file_returns_error(worker, tmp_path):
    response = worker.request({
        'id': 'thumb-missing',
        'cmd': 'make_thumbnail',
        'path': str(tmp_path / 'nope.jpg'),
        'cache_dir': str(tmp_path / 'cache'),
    })
    assert response['type'] == 'error'
    assert response['ok'] is False
    assert worker.request({'id': 'ping-after-thumb', 'cmd': 'ping'})['ok'] is True


def test_make_thumbnail_file_helper_handles_rgba(tmp_path):
    """带 alpha 的 PNG 也应转成 RGB JPEG，不能因为 alpha 通道报错"""
    from core.util import make_thumbnail_file

    source = tmp_path / 'alpha.png'
    Image.new('RGBA', (640, 480), (255, 0, 0, 128)).save(source)

    cache_dir = tmp_path / 'cache'
    thumb = make_thumbnail_file(str(source), str(cache_dir), max_size=200)

    thumb_path = Path(thumb)
    assert thumb_path.is_absolute()
    assert thumb_path.parent == cache_dir.resolve()
    with Image.open(thumb_path) as img:
        assert img.format == 'JPEG'
        assert img.mode == 'RGB'
        assert max(img.size) <= 200


def test_make_thumbnail_file_handles_heic(tmp_path):
    """HEIC 输入（依赖 pillow_heif）也应生成缩略图"""
    pytest.importorskip('pillow_heif')
    from core.util import make_thumbnail_file, register_heif_opener

    register_heif_opener()
    source = tmp_path / 'sample.heic'
    try:
        with Image.open(STANDARD_IMAGE) as img:
            img.convert('RGB').resize((640, 480)).save(source, format='HEIF')
    except Exception as exc:  # pragma: no cover - 编码器不可用时跳过
        pytest.skip(f'无法写出 HEIC 测试文件: {exc}')

    thumb = make_thumbnail_file(str(source), str(tmp_path / 'cache'), max_size=160)
    with Image.open(thumb) as img:
        assert img.format == 'JPEG'
        assert max(img.size) <= 160


# ==================== render_preview ====================

BUILTIN_PREVIEW_TEMPLATES = ['标准水印', '标准水印2', '背景模糊', '尼康专用背景模糊']


def _render_preview_payload(cache_dir: Path, **overrides) -> dict:
    payload = {
        'cmd': 'render_preview',
        'path': str(STANDARD_IMAGE),
        'template_name': TEMPLATE_NAME,
        'template_content': None,
        'style_overrides': None,
        'cache_dir': str(cache_dir),
        'max_size': 640,
    }
    payload.update(overrides)
    return payload


@pytest.mark.parametrize('template_name', BUILTIN_PREVIEW_TEMPLATES)
def test_render_preview_builtin_templates(worker, tmp_path, template_name):
    cache_dir = tmp_path / 'render-cache'
    response = worker.request(
        _render_preview_payload(cache_dir, id=f'render-{template_name}',
                                template_name=template_name),
        timeout=180,
    )

    assert response['type'] == 'result', response
    assert response['ok'] is True

    data = response['data']
    preview_path = Path(data['path'])
    assert preview_path.is_absolute()
    assert preview_path.exists()
    assert preview_path.suffix == '.jpg'
    assert preview_path.parent == cache_dir.resolve()
    assert preview_path.name.startswith('preview_')

    with Image.open(preview_path) as img:
        img.verify()
    with Image.open(preview_path) as img:
        assert img.format == 'JPEG'
        # 返回的宽高必须和落盘文件一致（前端按它布局）
        assert (data['width'], data['height']) == img.size
        assert img.width > 0 and img.height > 0


def test_render_preview_hits_cache(worker, tmp_path):
    cache_dir = tmp_path / 'render-cache'
    first = worker.request(_render_preview_payload(cache_dir, id='render-cache-1'))
    assert first['ok'] is True

    first_path = Path(first['data']['path'])
    mtime_before = first_path.stat().st_mtime_ns

    second = worker.request(_render_preview_payload(cache_dir, id='render-cache-2'))
    assert second['data'] == first['data']
    assert first_path.stat().st_mtime_ns == mtime_before

    # 换了样式开关就必须重新渲染（不同的缓存键）
    third = worker.request(_render_preview_payload(
        cache_dir, id='render-cache-3', style_overrides={'enable_shadow': True},
    ))
    assert third['data']['path'] != first['data']['path']


def test_render_preview_respects_max_size(worker, tmp_path):
    cache_dir = tmp_path / 'render-cache'
    response = worker.request(
        _render_preview_payload(cache_dir, id='render-small', max_size=320)
    )
    assert response['ok'] is True

    with Image.open(response['data']['path']) as img:
        # 水印模板会加底部白边，所以只断言不会远大于 max_size
        assert max(img.size) <= 320 * 2
        assert response['data']['width'] == img.width
        assert response['data']['height'] == img.height


def test_render_preview_uses_scaled_exif_dimensions(worker, tmp_path):
    """vw()/vh() 必须按预览尺寸算，否则圆角/阴影会按原图尺寸溢出"""
    cache_dir = tmp_path / 'render-cache'
    response = worker.request(_render_preview_payload(
        cache_dir, id='render-exif', template_name='标准水印2', max_size=400,
    ))
    assert response['ok'] is True

    width, height = response['data']['width'], response['data']['height']
    assert width > 0 and height > 0

    # 标准水印2 的 margin 用 vh(2)：预览尺寸下底部白边应在合理比例内
    with Image.open(STANDARD_IMAGE) as original:
        original_ratio = original.height / original.width
    # 预览宽高比与原图接近（允许底部白边带来的少量偏差）
    assert abs((height / width) - original_ratio) < 0.5


def test_render_preview_style_overrides(worker, tmp_path):
    cache_dir = tmp_path / 'render-cache'
    overrides = {
        'enable_rounded_corner': True,
        'rounded_radius_vh': 2.0,
        'enable_shadow': True,
        'enable_blur_bg': True,
        'custom_text': '自定义文案',
    }
    response = worker.request(_render_preview_payload(
        cache_dir, id='render-overrides', template_name='标准水印2',
        style_overrides=overrides,
    ))
    assert response['ok'] is True

    preview_path = Path(response['data']['path'])
    assert preview_path.exists()
    with Image.open(preview_path) as img:
        assert img.width > 0 and img.height > 0

    # 关掉全部开关同样要能渲染（背景模糊模板走 blur_radius=0 的空转分支）
    disabled = worker.request(_render_preview_payload(
        cache_dir, id='render-overrides-off', template_name='背景模糊',
        style_overrides={
            'enable_rounded_corner': False,
            'enable_shadow': False,
            'enable_blur_bg': False,
        },
    ))
    assert disabled['ok'] is True
    assert Path(disabled['data']['path']).exists()


@pytest.mark.parametrize('style_overrides', [
    None,
    {'enable_rounded_corner': True},
    {'enable_rounded_corner': False},
    {'enable_shadow': True},
    {'enable_shadow': False},
    {'enable_blur_bg': True},
    {'enable_blur_bg': False},
    {'enable_rounded_corner': True, 'enable_shadow': True, 'enable_blur_bg': True},
    {'enable_rounded_corner': False, 'enable_shadow': False, 'enable_blur_bg': False},
    {'custom_text': 'X'},
])
def test_render_preview_all_templates_with_overrides_never_crash(worker, tmp_path,
                                                                style_overrides):
    """任何开关组合都不能让任何一个内置模板崩溃"""
    from core.configs import get_templates_dir

    cache_dir = tmp_path / 'render-cache-all'
    templates = sorted(p.stem for p in get_templates_dir().glob('*.json'))
    assert templates, 'config/templates 下应有内置模板'

    for template_name in templates:
        response = worker.request(_render_preview_payload(
            cache_dir,
            id=f'render-{template_name}-{abs(hash(str(style_overrides))) % 10000}',
            template_name=template_name,
            style_overrides=style_overrides,
            max_size=240,
        ), timeout=180)
        assert response['type'] == 'result', (template_name, style_overrides, response)
        assert response['ok'] is True, (template_name, style_overrides, response)
        assert Path(response['data']['path']).exists()


def test_render_preview_inline_template_content(worker, tmp_path):
    cache_dir = tmp_path / 'render-cache'
    template_content = json.dumps([
        {
            'processor_name': 'rich_text',
            'text': 'INLINE {{ filename }}',
            'font_path': 'AlibabaPuHuiTi-2-85-Bold.otf',
            'height': '{{vh(4)}}',
            'color': 'red',
            'trim': True,
        },
        {
            'processor_name': 'alignment',
            'horizontal_alignment': 'right',
            'vertical_alignment': 'bottom',
            'offsets': '{{[[0,0],[vw(3), vh(3)]]}}',
        },
    ], ensure_ascii=False)

    response = worker.request(_render_preview_payload(
        cache_dir, id='render-inline', template_content=template_content,
        template_name=None,
    ), timeout=180)
    assert response['type'] == 'result', response
    assert response['ok'] is True

    with Image.open(response['data']['path']) as img:
        assert img.width > 0 and img.height > 0

    # 空字符串的 template_content 应当回退到 template_name
    fallback = worker.request(_render_preview_payload(
        cache_dir, id='render-inline-fallback', template_content='   ',
        template_name=TEMPLATE_NAME,
    ), timeout=180)
    assert fallback['ok'] is True


def test_render_preview_requires_template(worker, tmp_path):
    response = worker.request({
        'id': 'render-no-template',
        'cmd': 'render_preview',
        'path': str(STANDARD_IMAGE),
        'cache_dir': str(tmp_path / 'cache'),
    })
    assert response['type'] == 'error'
    assert response['ok'] is False


def test_render_preview_missing_file_returns_error(worker, tmp_path):
    response = worker.request({
        'id': 'render-missing',
        'cmd': 'render_preview',
        'path': str(tmp_path / 'nope.jpg'),
        'template_name': TEMPLATE_NAME,
        'cache_dir': str(tmp_path / 'cache'),
    })
    assert response['type'] == 'error'
    assert response['ok'] is False
    assert worker.request({'id': 'ping-after-render', 'cmd': 'ping'})['ok'] is True


# ==================== apply_style_overrides（纯函数） ====================

def _pipeline():
    return [
        {'processor_name': 'rounded_corner', 'border_radius': '10'},
        {'processor_name': 'shadow', 'shadow_color': 'black', 'shadow_radius': '20'},
        {'processor_name': 'watermark', 'left_bottom': {'processor_name': 'rich_text',
                                                        'text': 'original'}},
    ]


def test_apply_style_overrides_is_non_destructive():
    from worker import apply_style_overrides

    nodes = _pipeline()
    snapshot = json.dumps(nodes, sort_keys=True)
    apply_style_overrides(nodes, {'enable_rounded_corner': False,
                                  'enable_shadow': False,
                                  'custom_text': 'changed'}, 1000, 800)
    assert json.dumps(nodes, sort_keys=True) == snapshot


def test_apply_style_overrides_removes_and_inserts():
    from worker import apply_style_overrides

    removed = apply_style_overrides(_pipeline(),
                                    {'enable_rounded_corner': False,
                                     'enable_shadow': False}, 1000, 800)
    assert [n['processor_name'] for n in removed] == ['watermark']

    added = apply_style_overrides(
        [{'processor_name': 'rich_text', 'text': 'x'}],
        {'enable_rounded_corner': True, 'enable_shadow': True}, 1000, 800,
    )
    assert [n['processor_name'] for n in added] == [
        'rounded_corner', 'shadow', 'rich_text'
    ]
    assert added[0]['border_radius'] == str(max(4, int(min(1000, 800) * 0.015)))
    assert added[1]['shadow_radius'] == str(max(12, int(800 * 0.03)))
    assert added[1]['shadow_color'] == 'black'


def test_apply_style_overrides_radius_from_vh():
    from worker import apply_style_overrides

    nodes = apply_style_overrides(_pipeline(), {'rounded_radius_vh': 2.5}, 1000, 800)
    assert nodes[0]['border_radius'] == str(int(800 * 2.5 / 100))
    # 半径不小于 4px
    tiny = apply_style_overrides(_pipeline(), {'rounded_radius_vh': 0.001}, 1000, 800)
    assert int(tiny[0]['border_radius']) >= 4


def test_apply_style_overrides_custom_text():
    from worker import apply_style_overrides

    nodes = apply_style_overrides(_pipeline(), {'custom_text': '  hello  '}, 1000, 800)
    assert nodes[2]['left_bottom']['text'] == 'hello'

    # 没有 watermark 时退回到最后一个 rich_text
    rich = apply_style_overrides(
        [{'processor_name': 'rich_text', 'text': 'a'},
         {'processor_name': 'rich_text', 'text': 'b'}],
        {'custom_text': 'z'}, 1000, 800,
    )
    assert [n['text'] for n in rich] == ['a', 'z']

    # 结构完全不符时静默跳过，不抛异常
    assert apply_style_overrides([{'processor_name': 'margin'}],
                                 {'custom_text': 'x'}, 1000, 800) == [
               {'processor_name': 'margin'}]


def test_apply_style_overrides_keeps_select_indices_valid():
    """删除 / 插入节点时必须同步修正 select 下标，否则 merger 会索引错位"""
    from worker import apply_style_overrides

    nodes = [
        {'processor_name': 'rounded_corner', 'border_radius': '10'},
        {'processor_name': 'rich_text', 'text': 'a'},
        {'processor_name': 'rich_text', 'text': 'b'},
        {'processor_name': 'concat', 'select': '[2,3,4]'},
        {'processor_name': 'alignment', 'select': '[4,5]'},
    ]
    result = apply_style_overrides(nodes, {'enable_rounded_corner': False}, 1000, 800)

    # all_buffer 下标：0=初始 buffer，k=第 k-1 个节点的输出。
    # 删掉下标 0 的节点后，它的输出（原 all_buffer[1]）消失，
    # 原 [2,3,4] 变成 [1,2,3]，原 [4,5] 变成 [3,4]
    assert [n['processor_name'] for n in result] == [
        'rich_text', 'rich_text', 'concat', 'alignment'
    ]
    assert json.loads(result[2]['select']) == [1, 2, 3]
    assert json.loads(result[3]['select']) == [3, 4]


def test_apply_style_overrides_blur_keeps_node_when_disabled():
    from worker import apply_style_overrides

    nodes = [
        {'processor_name': 'blur', 'blur_radius': '30', 'buffer_path': ['/x.jpg']},
        {'processor_name': 'alignment', 'select': '[1,2]'},
    ]
    result = apply_style_overrides(nodes, {'enable_blur_bg': False}, 1000, 800)

    # 不能删节点（select 依赖下标），只把半径置 0
    assert [n['processor_name'] for n in result] == ['blur', 'alignment']
    assert result[0]['blur_radius'] == '0'
    assert json.loads(result[1]['select']) == [1, 2]


def test_apply_style_overrides_blur_enabled_wraps_simple_pipeline():
    from worker import apply_style_overrides

    result = apply_style_overrides(
        [{'processor_name': 'rich_text', 'text': 'x'}], {'enable_blur_bg': True},
        1000, 800,
    )
    names = [n['processor_name'] for n in result]
    assert names[0] == 'rich_text'
    assert 'blur' in names
    assert names[-1] == 'alignment'
    # 新增的节点用显式 select，指向正确输出
    assert json.loads(result[-1]['select']) == [2, 3]


def test_apply_style_overrides_none_is_passthrough():
    from worker import apply_style_overrides

    nodes = _pipeline()
    assert apply_style_overrides(nodes, None, 1000, 800) == nodes
    assert apply_style_overrides(nodes, {}, 1000, 800) == nodes
    assert apply_style_overrides([], {'enable_shadow': True}, 1000, 800) == []


# ==================== process_batch: style_overrides / 多目录 ====================

def test_process_batch_applies_style_overrides(worker, tmp_path):
    input_dir, output_dir, files = _make_batch_dirs(tmp_path)

    worker.send({
        'id': 'batch-overrides',
        'cmd': 'process_batch',
        'files': files,
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': '标准水印2',
        'override_existed': True,
        'quality': 90,
        'max_workers': 2,
        'style_overrides': {
            'enable_rounded_corner': False,
            'enable_shadow': False,
            'custom_text': 'BATCH',
        },
    })

    assert worker.wait_for('start', 'batch-overrides')['total'] == len(files)
    complete = worker.wait_for('complete', 'batch-overrides', timeout=240)

    assert complete['processed'] == len(files)
    assert complete['success'] == len(files), worker.stderr_text()
    assert complete['failure'] == 0

    for source in files:
        output_path = output_dir / os.path.relpath(source, input_dir)
        assert output_path.exists()
        with Image.open(output_path) as img:
            img.verify()


def test_process_batch_flat_output_when_input_folder_empty(worker, tmp_path):
    """input_folder 为空（拖拽导入）时输出平铺到 output_folder 根目录"""
    input_dir = tmp_path / 'loose'
    input_dir.mkdir()
    output_dir = tmp_path / 'output'
    output_dir.mkdir()

    files = []
    for i in range(2):
        target = input_dir / f'loose_{i}.jpeg'
        shutil.copyfile(STANDARD_IMAGE, target)
        files.append(str(target))

    worker.send({
        'id': 'batch-flat',
        'cmd': 'process_batch',
        'files': files,
        'input_folder': '',
        'output_folder': str(output_dir),
        'template_name': TEMPLATE_NAME,
        'override_existed': True,
        'max_workers': 2,
    })

    assert worker.wait_for('start', 'batch-flat')['total'] == len(files)
    complete = worker.wait_for('complete', 'batch-flat', timeout=240)
    assert complete['success'] == len(files), worker.stderr_text()

    assert sorted(p.name for p in output_dir.iterdir()) == sorted(
        Path(f).name for f in files
    )


def test_process_batch_falls_back_when_file_outside_input_folder(worker, tmp_path):
    """文件不在 input_folder 下（跨目录拖拽）时不能写出 output_folder 之外"""
    input_dir = tmp_path / 'input'
    other_dir = tmp_path / 'elsewhere' / 'nested'
    output_dir = tmp_path / 'output'
    for directory in (input_dir, other_dir, output_dir):
        directory.mkdir(parents=True)

    outside = other_dir / 'outside.jpeg'
    shutil.copyfile(STANDARD_IMAGE, outside)

    worker.send({
        'id': 'batch-outside',
        'cmd': 'process_batch',
        'files': [str(outside)],
        'input_folder': str(input_dir),
        'output_folder': str(output_dir),
        'template_name': TEMPLATE_NAME,
        'override_existed': True,
    })

    assert worker.wait_for('start', 'batch-outside')['total'] == 1
    complete = worker.wait_for('complete', 'batch-outside', timeout=240)
    assert complete['success'] == 1, worker.stderr_text()

    produced = output_dir / 'outside.jpeg'
    assert produced.exists()
    # 不能跑到 output_folder 外面
    assert output_dir.resolve() in produced.resolve().parents
    assert not (tmp_path / 'elsewhere' / 'output').exists()
