# Semi-Utils Pro

> 给照片批量添加水印的桌面应用：实时预览、模板化排版、一次导出整批照片。
>
> [![release](https://img.shields.io/github/v/release/d4yt1m3/semi-utils-gui)](https://github.com/d4yt1m3/semi-utils-gui/releases)
> [![download](https://img.shields.io/github/downloads/d4yt1m3/semi-utils-gui/total.svg)](https://github.com/d4yt1m3/semi-utils-gui/releases)
> [![license](https://img.shields.io/github/license/d4yt1m3/semi-utils-gui)](./LICENSE)

Semi-Utils Pro 的桌面端基于 **Tauri v2**，界面用 **React 19**
编写，图像处理全部由内置的**纯 Rust 引擎**完成 —— 不再依赖 Python、也不再有
外部工作进程，导入、预览和导出都在应用进程内运行。

## 命令行与 Agent

从 [Platform builds](https://github.com/d4yt1m3/semi-utils-gui/actions/workflows/platforms.yml) 下载对应系统的 `cli-系统-架构`，解开 ZIP 和其中的 `semi-utils-cli.tar.gz`。保留程序旁的 `config/`、`camera_bodies/`，或用 `SEMI_UTILS_ROOT` 指向包含这两个目录的文件夹。Windows 使用 `semi-utils.exe`。CLI 独立运行，无需打开桌面窗口。

```sh
./semi-utils templates
./semi-utils cameras
./semi-utils inspect "照片/样片.jpg"
./semi-utils render --template 标准水印 --output-dir 导出 --quality 95 照片
```

Agent 可以启动 `semi-utils run`，向标准输入写入一个 UTF-8 JSON 对象并关闭输入。也可使用 `{"command":"templates"}`、`{"command":"cameras"}` 或 `{"command":"inspect","path":"照片/样片.jpg"}`。下面的请求指定富士 X-T3 机身，竖图自动采用左机身、右原图的布局。

```json
{
  "command": "render",
  "inputs": ["照片/样片.jpg"],
  "output_dir": "导出",
  "template": "相机机身合成",
  "quality": 95,
  "overwrite": false,
  "style": {"template_settings":{"visual":{"camera_model":"FUJIFILM X-T3","photo_fit":"contain"}}}
}
```

- 标准输出只有一个 JSON 对象。退出码 `0` 表示成功或已跳过，`1` 表示批次有失败，`2` 表示参数、输入或资源错误。读取 `ok`、`error` 和批次计数 `success`、`skipped`、`failure`。逐张结果在 `results` 中，含 `input`、`status`、`error` 和可用时的 `outputs` 数组。明信片有正反两张图。
- `templates` 列出资源包内所有模板，含画廊隐藏项。可选 `--style` 接受与 JSON 中 `style` 相同的对象。质量默认为 90，范围 1–100。
- 可一次指定多个文件或目录，递归扫描 JPG、JPEG、PNG、HEIC。解码能力取决于系统环境。输出平铺到独立目录，统一为 JPG。目录不能在输入目录内，同批重名会整批拒绝。已有文件默认跳过，显式传 `--overwrite` 才替换。

## 跨平台开发版

[Platform builds](https://github.com/d4yt1m3/semi-utils-gui/actions/workflows/platforms.yml) 和 [Mobile builds](https://github.com/d4yt1m3/semi-utils-gui/actions/workflows/mobile.yml) 在 GitHub 托管运行器上编译，成功的任务单独上传产物，保留 7 天。开发版不发布到 Releases。

| 平台 | 开发产物 | 使用范围 |
| --- | --- | --- |
| Windows | NSIS 安装程序 | 桌面工作台 |
| macOS | .app 压缩包 | Apple 芯片桌面工作台 |
| Linux | .deb | Ubuntu 24.04 x86_64 桌面工作台 |
| Android | 调试 APK | 手机编辑器 |
| iOS | 模拟器和未签名设备版 .app 压缩包 | iPhone 和 iPad |
| HarmonyOS NEXT | 未签名 HAP | 手机和平板开发工程 |

手机编辑器使用本地 WebView 和系统文件选择器。可一次选入多张 JPEG、PNG，逐张预览和保存 JPEG。支持标准水印、黑框、机身合成、题注和按住对比原图。机型自动匹配和手动选择共用桌面机身清单。竖图时机身逆时针旋转，原图拼在右侧。

手机端独立使用 Canvas 渲染。标准水印和黑框将原图长边限制在 3840 像素以内，机身合成按素材尺寸输出。导出不会复制原文件的 EXIF。桌面的模板源码编辑、PNG 签名及批量导出暂未移植。HEIC 转换目前只在 macOS 桌面端提供。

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
  双击预览切换缩放。左右方向键按底片栏筛选结果切换照片。
- **模板**：默认展示 9 套内置模板，支持搜索、收藏和自定义签名。在「调整」中可设置模板参数。相机机身默认按 EXIF 识别，也可以手动选择。
- **底片栏**：筛选后的全选、反选、取消选择和移除只影响当前结果。导出包含全部勾选的照片，筛选外的已选数量会单独显示。
- **模板编辑器**：内置 CodeMirror 6 编辑器，模板是 Jinja 风格的 JSON
  （由 `minijinja` 渲染），可以复制内置模板后改成自己的样式。
- **样式微调**：圆角、阴影、背景模糊、自定义文案、画幅比例与锁定色板，
  全局和单张照片分别生效，**重启应用后仍然保留**（写入 `localStorage`）。
- **EXIF 覆盖**：为胶片扫描件或被剥离信息的照片手动指定机型、镜头、焦距、
  光圈、快门、ISO 与拍摄时间。
- **模板精调**：35 个内置模板有各自的可视化参数（文字颜色、字号、留白、
  系统字体等），同样会自动保存。
- **PNG 签名**：导入自定义签名图片，设置锚点、尺寸、透明度和边距后叠加到照片上。
- **明信片标志**：为明信片模板导入自定义标志素材，可调整标志大小与位置；
  导出时输出正反两张成对的明信片 JPEG。
- **批量导出**：可设置输出目录、JPEG 质量、子采样与覆盖策略，导出过程显示
  进度并支持取消；结束后可展开失败 / 跳过明细并复制报告。
- **应用更新**：默认手动检查更新，可在设置中开启启动时检查。Windows 支持
  在应用内直接下载并安装更新。
- **深浅色主题**：默认深色工作室风格，主题选择会记住。

## 模板预览

画廊默认展示 9 套。另有 4 套旧版模糊模板由智能背景模糊替代，23 套暂时隐藏。旧配置中正在使用的暂隐藏模板会保留到切换为止。以下列出全部内置资源。预览图由应用内置，指向
[`desktop/public/previews/`](desktop/public/previews)。

### 背景模糊（7，画廊显示 2）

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

### 参数水印（7，画廊显示 2）

| 模板 | 预览 |
| --- | --- |
| 右下角参数 | [![右下角参数](./desktop/public/previews/normal1.jpeg)](./desktop/public/previews/normal1.jpeg) |
| 文件夹名+右下角参数 | [![文件夹名+右下角参数](./desktop/public/previews/normal2.jpeg)](./desktop/public/previews/normal2.jpeg) |
| 橙色日期压印 | [![橙色日期压印](./desktop/public/previews/orange_date.jpeg)](./desktop/public/previews/orange_date.jpeg) |
| 赛博霓虹 | [![赛博霓虹](./desktop/public/previews/cyber_neon.jpeg)](./desktop/public/previews/cyber_neon.jpeg) |
| 暖色大地系 | [![暖色大地系](./desktop/public/previews/earth_tones.jpeg)](./desktop/public/previews/earth_tones.jpeg) |
| 相机机身合成 | [![相机机身合成](./desktop/public/previews/camera_body.jpeg)](./desktop/public/previews/camera_body.jpeg) |
| 相机机身合成-横版 | [![相机机身合成-横版](./desktop/public/previews/camera_body_wide.jpeg)](./desktop/public/previews/camera_body_wide.jpeg) |

### 边框与画幅（17，画廊暂时隐藏）

| 模板 | 预览 |
| --- | --- |
| 宝丽来撕边 | [![宝丽来撕边](./desktop/public/previews/polaroid_torn_edge.jpeg)](./desktop/public/previews/polaroid_torn_edge.jpeg) |
| 小红书竖版3比4封面 | [![小红书竖版3比4封面](./desktop/public/previews/xhs_editorial_cover.jpeg)](./desktop/public/previews/xhs_editorial_cover.jpeg) |
| 联系印样网格 | [![联系印样网格](./desktop/public/previews/contact_sheet.jpeg)](./desktop/public/previews/contact_sheet.jpeg) |
| 极简黑白线框 | [![极简黑白线框](./desktop/public/previews/minimal_hairline.jpeg)](./desktop/public/previews/minimal_hairline.jpeg) |
| 博物馆超大留白 | [![博物馆超大留白](./desktop/public/previews/museum_wide_mat.jpeg)](./desktop/public/previews/museum_wide_mat.jpeg) |
| 120中画幅6×6方片 | [![120中画幅6×6方片](./desktop/public/previews/medium_format_6x6.jpeg)](./desktop/public/previews/medium_format_6x6.jpeg) |
| 依尔福黑白暗房 | [![依尔福黑白暗房](./desktop/public/previews/ilford_hp5_darkroom.jpeg)](./desktop/public/previews/ilford_hp5_darkroom.jpeg) |
| 柯达Portra胶片条 | [![柯达Portra胶片条](./desktop/public/previews/kodak_portra_400.jpeg)](./desktop/public/previews/kodak_portra_400.jpeg) |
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
> 完整的模板定义见 [`config/templates`](config/templates)（36 个 JSON 文件）。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面壳 | Tauri v2（Rust） |
| 前端 | React 19 · TypeScript · Vite 6 · Tailwind CSS v4 · shadcn/ui |
| 图像引擎 | 纯 Rust：`image`、`zune-jpeg`、`fast_image_resize`、`ab_glyph`、`minijinja`、`fontdb`，位于 `desktop/src-tauri/src/engine`；`rayon` 并行 + `fast_image_resize` SIMD 缩放 |
| 测试 | Vitest + Testing Library（前端）· `cargo test --release`（Rust） |
| CI | GitHub Actions 在 macOS 和 Windows 上分别执行类型检查、前端测试、前端构建和 Rust 测试 |

## 目录结构

```
.
├── config/                 运行配置与模板
│   ├── config.ini          输入 / 输出目录、质量、默认模板
│   ├── templates/          36 个内置模板（Jinja 风格 JSON）
│   ├── fonts/              模板使用的字体
│   ├── logos/              相机品牌 Logo
│   └── signatures/         签名图片与描述文件
├── desktop/                Tauri 应用
│   ├── src/                React 前端
│   │   ├── components/     工作室界面（舞台、检查器、对话框、UI 原语）
│   │   ├── hooks/          状态、预览与持久化 hooks
│   │   ├── lib/            IPC 封装、模板表、样式表
│   │   └── test/           Vitest 全局 setup
│   ├── public/previews/    36 个内置模板的预览图（35 个 JPEG）
│   ├── src-tauri/          Rust 后端与图像引擎
│   │   └── resources/      内置资源（exiftool、camera_bodies 机身图）
│   └── vitest.config.ts    前端测试配置
├── static/                 Rust 测试与图标素材
│   ├── standard1.jpeg      引擎单元测试用的样张
│   └── logo.ico            保留的 Windows 图标素材
├── tools/
│   └── gen_style_schema.py 生成前后端共享的模板精调参数表（仅代码生成脚本）
├── mobile/                 Android、iOS、HarmonyOS NEXT 和共用离线编辑器
└── .github/workflows/      自动测试、开发构建与桌面发布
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
pnpm test                        # 运行前端测试
pnpm build                       # 类型检查 + 生产构建

cd src-tauri
cargo test --release             # 运行 Rust 单元测试和集成测试
```

模板精调参数表由脚本生成，改动 `tools/gen_style_schema.py` 后需要重新生成并
提交两个产物：

```sh
python -X utf8 tools/gen_style_schema.py
python -X utf8 tools/gen_style_schema.py --check   # 校验是否已同步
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

## 致谢

### 相机机身屏幕合成

竖图使用左右拼图。左侧机身逆时针旋转 90°，屏幕内的照片与机身下方的参数保持正向，右侧等比显示完整原图。横图和方图沿用原有布局。

富士 X-T3 使用 AI 生成的银黑款机身示意图，参考[实机背面布局](https://www.resetdigitale.it/fotocamera-fuji-fujifilm-x-t3-18-55-silver-p88132.html)独立标定屏幕坐标。选择相机机身合成模板后，应用会读取照片中的 X-T3 或 XT3 机型信息。

其他机身图与屏幕坐标数据来自以下开源项目：

- **[see-through-camera](https://github.com/AaronyfDesign/see-through-camera)** — Apache License 2.0
  提供 Nikon / Sony / Canon / Hasselblad 等机型的机身图与屏幕四角坐标。
- **[FotoFrame](https://github.com/h2fe1/FotoFrame)** — MIT License
  提供 Leica / Panasonic / Ricoh / Hasselblad / Sony 等机型的机身图与 EXIF 匹配规则。

上述两个项目的机身图版权归各原作者所有，本项目仅按上述许可证使用。感谢两位作者的公开分享。

机身资源位于 [`desktop/src-tauri/resources/camera_bodies`](desktop/src-tauri/resources/camera_bodies)：
`catalog.json` 是合并后的统一清单（机型、屏幕四角坐标、EXIF 匹配规则），
`LICENSES/` 保留了上述两个项目的许可证原文。上游图片按长边 1600 px 重新采样并
保留 alpha 通道，屏幕坐标同步等比缩放。

## 许可证

本项目基于 [Apache License 2.0](LICENSE) 发布，并保留原项目
[leslievan/semi-utils](https://github.com/leslievan/semi-utils) 的署名与许可声明。

### exiftool

应用可选地调用 [exiftool](https://exiftool.org/) 读取 EXIF，其发布基于
GPL v1 + Artistic License 2.0；打包时 `exiftool` 作为独立可执行文件随应用分发。
