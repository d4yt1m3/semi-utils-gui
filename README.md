# Semi-Utils Pro

> 给照片批量添加水印的桌面应用：实时预览、模板化排版、一次导出整批照片。
>
> [![release](https://img.shields.io/github/v/release/d4yt1m3/semi-utils-gui)](https://github.com/d4yt1m3/semi-utils-gui/releases)
> [![download](https://img.shields.io/github/downloads/d4yt1m3/semi-utils-gui/total.svg)](https://github.com/d4yt1m3/semi-utils-gui/releases)
> [![license](https://img.shields.io/github/license/d4yt1m3/semi-utils-gui)](./LICENSE)

Semi-Utils Pro 是一个基于 **Tauri v2** 的跨平台桌面工具。界面用 **React 19**
编写，图像处理全部由内置的**纯 Rust 引擎**完成 —— 不再依赖 Python、也不再有
外部工作进程，导入、预览和导出都在应用进程内运行。

## 下载

- **Releases**：<https://github.com/d4yt1m3/semi-utils-gui/releases>
  （提供 macOS（Apple 芯片 / arm64）与 Windows 安装包；Windows 构建支持
  在应用内检查并安装更新）
- 源码构建见下方[开发](#开发)章节。

> 本项目是 [leslievan/semi-utils](https://github.com/leslievan/semi-utils) 的
> 后续版本（Semi-Utils Pro 3.0）。原始的 Python 实现已经移除，其代码仍然保留在
> [`python-legacy`](https://github.com/d4yt1m3/semi-utils-gui/tree/python-legacy)
> 标签中，需要时可以回溯。

## 功能

- **批量导入**：选择照片或整个文件夹，也可以直接把文件拖进窗口。
- **实时预览**：参数改动后立即重绘水印预览，按住 `Space` 对比原图，
  `←` / `→` 在底片栏中切换照片。
- **24 个内置模板**：按「背景模糊 / Logo 水印 / 参数水印 / 边框与画幅」四类
  分组，涵盖标准 EXIF 水印、尼康 / 索尼 / 富士风格模糊、拍立得、明信片、
  杂志边栏、电影宽银幕、哈苏中画幅1比1、小红书3比4画幅等排版。
- **模板编辑器**：内置 CodeMirror 6 编辑器，模板是 Jinja 风格的 JSON
  （由 `minijinja` 渲染），可以复制内置模板后改成自己的样式。
- **样式微调**：圆角、阴影、背景模糊、自定义文案、画幅比例与锁定色板，
  全局和单张照片分别生效，**重启应用后仍然保留**（写入 `localStorage`）。
- **EXIF 覆盖**：为胶片扫描件或被剥离信息的照片手动指定机型、镜头、焦距、
  光圈、快门、ISO 与拍摄时间。
- **模板精调**：每个内置模板有自己的可视化参数（文字颜色、字号、留白、
  系统字体等），同样会自动保存。
- **PNG 签名**：导入自定义签名图片，设置锚点、尺寸、透明度和边距后叠加到照片上。
- **明信片标志**：为明信片模板导入自定义标志素材，可调整标志大小与位置；
  导出时输出正反两张成对的明信片 JPEG。
- **批量导出**：可设置输出目录、JPEG 质量、子采样与覆盖策略，导出过程显示
  进度并支持取消；结束后可展开失败 / 跳过明细并复制报告。
- **Windows 自动更新**：应用启动时检查 GitHub Releases，Windows 构建支持
  在应用内直接下载并安装更新。
- **深浅色主题**：默认深色工作室风格，主题选择会记住。

## 模板预览

内置模板按四个分组组织，完整清单如下。预览图由应用内置，指向
[`desktop/public/previews/`](desktop/public/previews)。

### 背景模糊（7，画廊显示 3）

| 模板 | 预览 |
| --- | --- |
| 智能背景模糊 | [![智能背景模糊](./desktop/public/previews/blur.jpeg)](./desktop/public/previews/blur.jpeg) |
| 背景模糊 | [![背景模糊](./desktop/public/previews/blur.jpeg)](./desktop/public/previews/blur.jpeg) |
| 尼康专用背景模糊 | [![尼康专用背景模糊](./desktop/public/previews/nikon_blur.jpeg)](./desktop/public/previews/nikon_blur.jpeg) |
| 索尼专用背景模糊 | [![索尼专用背景模糊](./desktop/public/previews/sony_blur.jpeg)](./desktop/public/previews/sony_blur.jpeg) |
| 富士专用背景模糊 | [![富士专用背景模糊](./desktop/public/previews/fuji_blur.jpeg)](./desktop/public/previews/fuji_blur.jpeg) |
| 小红书3比4画幅 | [![小红书3比4画幅](./desktop/public/previews/xhs_3_4.jpeg)](./desktop/public/previews/xhs_3_4.jpeg) |
| 磨砂玻璃浮卡 | [![磨砂玻璃浮卡](./desktop/public/previews/glass_card.jpeg)](./desktop/public/previews/glass_card.jpeg) |

### Logo 水印（5）

| 模板 | 预览 |
| --- | --- |
| logo居中 | [![logo居中](./desktop/public/previews/center_logo.jpeg)](./desktop/public/previews/center_logo.jpeg) |
| 标准水印 | [![标准水印](./desktop/public/previews/standard1.jpeg)](./desktop/public/previews/standard1.jpeg) |
| 标准水印2 | [![标准水印2](./desktop/public/previews/standard2.jpeg)](./desktop/public/previews/standard2.jpeg) |
| 色卡画廊 | [![色卡画廊](./desktop/public/previews/palette_gallery.jpeg)](./desktop/public/previews/palette_gallery.jpeg) |
| 美术馆卡纸 | [![美术馆卡纸](./desktop/public/previews/museum_mat.jpeg)](./desktop/public/previews/museum_mat.jpeg) |

### 参数水印（3）

| 模板 | 预览 |
| --- | --- |
| 右下角参数 | [![右下角参数](./desktop/public/previews/normal1.jpeg)](./desktop/public/previews/normal1.jpeg) |
| 文件夹名+右下角参数 | [![文件夹名+右下角参数](./desktop/public/previews/normal2.jpeg)](./desktop/public/previews/normal2.jpeg) |
| 橙色日期压印 | [![橙色日期压印](./desktop/public/previews/orange_date.jpeg)](./desktop/public/previews/orange_date.jpeg) |

### 边框与画幅（9）

| 模板 | 预览 |
| --- | --- |
| 拍立得 | [![拍立得](./desktop/public/previews/polaroid.jpeg)](./desktop/public/previews/polaroid.jpeg) |
| 135胶片底片 | [![135胶片底片](./desktop/public/previews/film_135.jpeg)](./desktop/public/previews/film_135.jpeg) |
| 哈苏中画幅1比1 | [![哈苏中画幅1比1](./desktop/public/previews/hasselblad_1_1.jpeg)](./desktop/public/previews/hasselblad_1_1.jpeg) |
| 电影宽银幕 | [![电影宽银幕](./desktop/public/previews/cinema_letterbox.jpeg)](./desktop/public/previews/cinema_letterbox.jpeg) |
| 暗黑徕卡极简 | [![暗黑徕卡极简](./desktop/public/previews/dark_leica.jpeg)](./desktop/public/previews/dark_leica.jpeg) |
| 暗房黑边留白 | [![暗房黑边留白](./desktop/public/previews/darkroom_black.jpeg)](./desktop/public/previews/darkroom_black.jpeg) |
| 65比24全景留边 | [![65比24全景留边](./desktop/public/previews/panorama_65_24.jpeg)](./desktop/public/previews/panorama_65_24.jpeg) |
| 杂志边栏 | [![杂志边栏](./desktop/public/previews/magazine_sidebar.jpeg)](./desktop/public/previews/magazine_sidebar.jpeg) |
| 明信片 | [![明信片](./desktop/public/previews/postcard.jpeg)](./desktop/public/previews/postcard.jpeg) |

> 「智能背景模糊」与「背景模糊」共用同一张预览图 `blur.jpeg`。当
> 「智能背景模糊」存在时，画廊会隐藏「背景模糊」以及尼康 / 索尼 / 富士三个
> 旧版模糊模板，只在模板 JSON 中保留它们。
> 完整的模板定义见 [`config/templates`](config/templates)（24 个 JSON 文件）。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面壳 | Tauri v2（Rust） |
| 前端 | React 19 · TypeScript · Vite 6 · Tailwind CSS v4 · shadcn/ui |
| 图像引擎 | 纯 Rust：`image`、`zune-jpeg`、`fast_image_resize`、`ab_glyph`、`minijinja`、`fontdb`，位于 `desktop/src-tauri/src/engine`；`rayon` 并行 + `fast_image_resize` SIMD 缩放 |
| 测试 | Vitest + Testing Library（前端）· `cargo test --release`（Rust） |
| CI | GitHub Actions（`.github/workflows/ci.yml`：类型检查 → 前端测试 → 前端构建 → Rust 测试） |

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
│   │   ├── components/     工作室界面（舞台、检查器、对话框、UI 原语）
│   │   ├── hooks/          状态、预览与持久化 hooks
│   │   ├── lib/            IPC 封装、模板表、样式表
│   │   └── test/           Vitest 全局 setup
│   ├── public/previews/    24 个内置模板的预览图（23 个 JPEG）
│   ├── src-tauri/          Rust 后端与图像引擎
│   └── vitest.config.ts    前端测试配置
├── static/                 Rust 测试与图标素材
│   ├── standard1.jpeg      引擎单元测试用的样张
│   └── logo.ico            保留的 Windows 图标素材
├── tools/
│   └── gen_style_schema.py 生成前后端共享的模板精调参数表（仅代码生成脚本）
└── .github/workflows/      CI 与 macOS / Windows 打包流水线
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
- **不需要 Python**：图像处理与模板渲染都在 Rust 引擎内完成。
  `tools/gen_style_schema.py` 只是可选的代码生成脚本。

### 安装与运行

```sh
cd desktop
pnpm install
pnpm dev                          # 仅前端：Vite 开发服务器（http://localhost:1420）
pnpm dlx @tauri-apps/cli@2 dev    # 完整应用：Tauri 外壳 + Rust 引擎
```

开发模式直接读取仓库根目录的 `config/`，修改模板后刷新预览即可生效。

### 检查与测试

```sh
cd desktop
pnpm typecheck                   # tsc --noEmit
pnpm test                        # Vitest（116 个用例）
pnpm build                       # 类型检查 + 生产构建

cd src-tauri
cargo test --release             # 167 个测试通过，1 个忽略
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

本项目基于 [Apache License 2.0](LICENSE) 发布，并保留原项目
[leslievan/semi-utils](https://github.com/leslievan/semi-utils) 的署名与许可声明。

### exiftool

应用可选地调用 [exiftool](https://exiftool.org/) 读取 EXIF，其发布基于
GPL v1 + Artistic License 2.0；打包时 `exiftool` 作为独立可执行文件随应用分发。
