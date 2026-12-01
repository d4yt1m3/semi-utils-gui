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
