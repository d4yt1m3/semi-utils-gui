#!/usr/bin/env node
/**
 * Builds the Python sidecar (`semi-utils-worker`) that is bundled with the
 * desktop application and copies it to
 * `desktop/src-tauri/binaries/semi-utils-worker-<target-triple>`.
 *
 * Usage:
 *   node desktop/scripts/build-sidecar.mjs
 *
 * The script
 *   1. detects the current Rust target triple (`rustc -vV` -> `host: ...`),
 *   2. runs PyInstaller with `build_worker.spec` (repository root),
 *   3. copies the resulting binary next to the Tauri sources.
 */

import { execFileSync, execSync } from 'node:child_process'
import { existsSync, chmodSync, copyFileSync, mkdirSync, readdirSync, statSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const scriptDir = dirname(fileURLToPath(import.meta.url))
const desktopDir = resolve(scriptDir, '..')
const repoRoot = resolve(desktopDir, '..')

const SIDECAR_NAME = 'semi-utils-worker'
const SPEC_FILE = join(repoRoot, 'build_worker.spec')
const TARGET_DIR = join(desktopDir, 'src-tauri', 'binaries')
const PYINSTALLER_DIST = join(repoRoot, 'dist')

function log(message) {
  console.log(`[build-sidecar] ${message}`)
}

function fail(message) {
  console.error(`[build-sidecar] ERROR: ${message}`)
  process.exit(1)
}

/** Returns the host target triple of the installed Rust toolchain. */
function detectTargetTriple() {
  try {
    const output = execFileSync('rustc', ['-vV'], { encoding: 'utf8' })
    const match = output.split(/\r?\n/).find((line) => line.startsWith('host:'))
    if (match) {
      const triple = match.slice('host:'.length).trim()
      if (triple) {
        return triple
      }
    }
  } catch (error) {
    fail(`无法执行 rustc -vV: ${error.message}`)
  }
  fail('无法从 `rustc -vV` 中解析 host target triple')
}

/** Resolves the PyInstaller command (venv -> PATH -> `uv run --with pyinstaller`). */
function resolvePyInstallerCommand() {
  const isWindows = process.platform === 'win32'
  const venvBin = isWindows
    ? join(repoRoot, '.venv', 'Scripts', 'pyinstaller.exe')
    : join(repoRoot, '.venv', 'bin', 'pyinstaller')

  if (existsSync(venvBin)) {
    return { bin: venvBin, prefixArgs: [] }
  }

  try {
    execFileSync(isWindows ? 'where' : 'which', ['pyinstaller'], { stdio: 'ignore' })
    return { bin: 'pyinstaller', prefixArgs: [] }
  } catch {
    // fall through
  }

  try {
    execFileSync(isWindows ? 'where' : 'which', ['uv'], { stdio: 'ignore' })
    return { bin: 'uv', prefixArgs: ['run', '--with', 'pyinstaller', 'pyinstaller'] }
  } catch {
    // fall through
  }

  fail('未找到 pyinstaller 或 uv，请先安装 pyinstaller（例如 `uv tool install pyinstaller` 或 `pip install pyinstaller`）')
}

/** Runs PyInstaller with the worker spec. */
function buildWithPyInstaller() {
  if (!existsSync(SPEC_FILE)) {
    fail(`未找到 PyInstaller 配置文件: ${SPEC_FILE}`)
  }

  const { bin, prefixArgs } = resolvePyInstallerCommand()
  const args = [...prefixArgs, '--noconfirm', '--clean', SPEC_FILE]

  log(`运行 ${bin} ${args.join(' ')}`)
  try {
    execFileSync(bin, args, {
      cwd: repoRoot,
      stdio: 'inherit',
      env: { ...process.env, PYINSTALLER_CONFIG_DIR: join(repoRoot, 'build', 'pyinstaller') },
    })
  } catch (error) {
    fail(`pyinstaller 失败: ${error.message}`)
  }
}

/** Finds the binary that PyInstaller has produced. */
function findBuiltBinary() {
  const isWindows = process.platform === 'win32'
  const binaryName = isWindows ? `${SIDECAR_NAME}.exe` : SIDECAR_NAME

  const candidates = [
    join(PYINSTALLER_DIST, binaryName),
    join(PYINSTALLER_DIST, SIDECAR_NAME, binaryName),
  ]

  for (const candidate of candidates) {
    if (existsSync(candidate) && statSync(candidate).isFile()) {
      return candidate
    }
  }

  // Fall back to the newest executable inside `dist/`.
  if (existsSync(PYINSTALLER_DIST)) {
    const files = []
    const walk = (dir) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = join(dir, entry.name)
        if (entry.isDirectory()) {
          walk(full)
        } else if (entry.isFile()) {
          files.push(full)
        }
      }
    }
    walk(PYINSTALLER_DIST)

    const executables = files.filter((file) => {
      const name = file.toLowerCase()
      return name.endsWith('.exe') || (!isWindows && !name.endsWith('.py'))
    })

    if (executables.length > 0) {
      executables.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)
      return executables[0]
    }
  }

  return null
}

function main() {
  const triple = detectTargetTriple()
  log(`目标平台: ${triple}`)

  buildWithPyInstaller()

  const built = findBuiltBinary()
  if (!built) {
    fail(`未在 ${PYINSTALLER_DIST} 中找到 PyInstaller 输出`)
  }

  mkdirSync(TARGET_DIR, { recursive: true })

  const isWindows = process.platform === 'win32'
  const target = join(
    TARGET_DIR,
    `${SIDECAR_NAME}-${triple}${isWindows ? '.exe' : ''}`,
  )

  copyFileSync(built, target)
  if (!isWindows) {
    chmodSync(target, 0o755)
  }

  log(`已生成 sidecar: ${target}`)
}

main()
