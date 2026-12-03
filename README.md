# Semi-Utils Pro

> 给照片批量添加水印的桌面应用：实时预览、模板化排版、一次导出整批照片。

Semi-Utils Pro 是一个基于 Tauri v2 的跨平台桌面工具。界面用 React 19 编写，
图像处理全部由内置的 Rust 引擎完成（不再依赖 Python 或外部工作进程），
因此导入、预览和导出都在应用进程内运行。

## 功能

- **批量导入**：选择照片或整个文件夹，也可以直接把文件拖进窗口。
- **实时预览**：参数改动后立即重绘水印预览，支持按住 `Space` 对比原图，
  `←` / `→` 在底片栏中切换照片。
- **24 个内置模板**：按「背景模糊 / Logo 水印 / 参数水印 / 边框与画幅」分类，
  涵盖标准 EXIF 水印、尼康 / 索尼 / 富士风格模糊、拍立得、明信片、杂志边栏、
  电影宽银幕、哈苏 1:1、小红书 3:4 等排版。
- **模板编辑器**：内置 CodeMirror 6 编辑器，模板是 Jinja 风格的 JSON
  （由 `minijinja` 渲染），可以复制内置模板后改成自己的样式。
- **样式微调**：圆角、阴影、背景模糊、自定义文案、画幅比例与锁定色板，
  全局和单张照片分别生效，重启应用后仍然保留。
- **模板精调**：每个内置模板有自己的可视化参数（文字颜色、字号、留白等），
  同样会自动保存。
- **PNG 签名**：导入签名图片，按模板位置叠加到照片上。
- **批量导出**：可设置输出目录、JPEG 质量、子采样与覆盖策略，导出过程显示
  进度并支持取消。
- **深浅色主题**：默认深色工作室风格，主题选择会记住。

## 模板预览

| 标准水印 | 明信片 | 拍立得 |
| --- | --- | --- |
| ![标准水印](desktop/public/previews/standard1.jpeg) | ![明信片](desktop/public/previews/postcard.jpeg) | ![拍立得](desktop/public/previews/polaroid.jpeg) |

| 小红书 3:4 | 哈苏 1:1 | 135 胶片 |
| --- | --- | --- |
| ![小红书 3:4](desktop/public/previews/xhs_3_4.jpeg) | ![哈苏 1:1](desktop/public/previews/hasselblad_1_1.jpeg) | ![135 胶片](desktop/public/previews/film_135.jpeg) |

完整模板列表见 [`config/templates`](config/templates)。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面壳 | Tauri v2（Rust） |
| 前端 | React 19 · TypeScript · Vite 6 · Tailwind CSS v4 · shadcn/ui |
| 图像引擎 | Rust：`image`、`minijinja`、`fontdue` 等，位于 `desktop/src-tauri/src/engine` |
| 测试 | Vitest + Testing Library（前端）· `cargo test`（Rust） |
| CI | GitHub Actions（提交与 PR 跑类型检查、前端测试、构建和 Rust 测试） |

## 目录结构

```
.
├── config/                 运行配置与模板
│   ├── config.ini          输入 / 输出目录、质量、默认模板
│   ├── templates/          24 个内置模板（Jinja 风格 JSON）
│   ├── fonts/              模板使用的字体
│   ├── logos/              相机品牌 Logo
│   └── signatures/         签名图片与描述文件
├── desktop/                Tauri 应用
│   ├── src/                React 前端
│   ├── public/previews/    模板预览图
│   └── src-tauri/          Rust 后端与图像引擎
├── static/                 Logo 与测试用图片
└── tools/
    └── gen_style_schema.py 生成前后端共享的模板精调参数表
```

## 开发

### 环境要求

- Node.js 22 及以上，pnpm 12.14（与 `desktop/package.json` 的
  `packageManager` 保持一致）：

  ```sh
  corepack enable
  corepack prepare pnpm@12.14.0 --activate
  ```

- Rust stable 工具链（`rustup`）。
- 各平台的 Tauri 系统依赖，见
  [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)。
  macOS 需要 Xcode Command Line Tools。
- `exiftool` 可选：应用会优先用内置的 Rust 解析器读取 EXIF，缺失的字段再交给
  `exiftool`。开发时把 `exiftool` 放到仓库根目录的 `exiftool/` 或 `PATH` 中即可；
  正式打包时由 CI 下载并放进 `desktop/src-tauri/resources/exiftool`。

### 安装与运行

```sh
cd desktop
pnpm install
pnpm dlx @tauri-apps/cli@2 dev
```

开发模式直接读取仓库根目录的 `config/`，修改模板后刷新预览即可生效。

### 检查与测试

```sh
cd desktop
pnpm typecheck                    # tsc --noEmit
pnpm test                         # Vitest，79 个用例
pnpm build                        # 类型检查 + 生产构建

cd src-tauri
cargo test --release              # 167 个测试通过，1 个忽略
```

模板精调参数表由脚本生成，改动 `tools/gen_style_schema.py` 后需要重新生成并
提交两个产物：

```sh
python3 tools/gen_style_schema.py
python3 tools/gen_style_schema.py --check   # 校验是否已同步
```

### 打包

```sh
cd desktop
pnpm dlx @tauri-apps/cli@2 build
```

产物位于 `desktop/src-tauri/target/release/bundle/`。推送 `v*` 标签会触发
`.github/workflows/build_macos_pkg.yml` 与 `build_win_pkg.yml`，自动下载
`exiftool`、打包并上传到 GitHub Release。当前 macOS 产物只包含 Apple 芯片
（arm64）版本。

## 许可证

本项目基于 [Apache License 2.0](LICENSE) 发布。

应用可选地调用 [exiftool](https://exiftool.org/) 读取 EXIF，其发布基于
GPL v1 + Artistic License 2.0；打包时 `exiftool` 作为独立可执行文件随应用分发。