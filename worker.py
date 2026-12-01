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
"""
import argparse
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
PREVIEW_CACHE_DIR_NAME = 'semi-utils-preview'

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


# ==================== Worker ====================

class Worker:
    """NDJSON 命令处理器"""

    def __init__(self, log_dir: Optional[str] = None, log_level: Optional[str] = None):
        # 触发处理器注册 + pillow_heif 注册（processor/__init__.py 的副作用）
        import processor  # noqa: F401

        from core.configs import load_config
        from core.logger import logger, setup_logging
        from core.util import convert_heic_to_jpeg_file, get_exif, get_template
        from processor.core import start_process

        self.logger = logger
        self.load_config = load_config
        self._get_exif = get_exif
        self._convert_heic = convert_heic_to_jpeg_file
        self._get_template = get_template
        self._start_process = start_process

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
                     subsampling: Optional[int], files: List[str]) -> Dict[str, Any]:
        """处理单个文件，永远返回结果字典，不抛异常"""
        source = Path(file_path)
        current = source.name
        try:
            if not source.exists():
                return {'current': current, 'status': 'failure',
                        'output_path': None, 'error': f'文件不存在: {file_path}'}

            if input_folder:
                relative_path = os.path.relpath(str(source), input_folder)
            else:
                relative_path = source.name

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
            self._start_process(
                json.loads(final_template),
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
