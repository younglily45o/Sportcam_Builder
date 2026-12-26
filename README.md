# Sportcam Builder

**Sportcam Builder** 是支持联咏 LVGL 7 和上游 LVGL 9.6 的桌面界面编辑器。你可以在桌面上设计页面、管理图片和多语言文本，再将工程导出为固件使用的 C 代码和资源。

[前往 GitHub Releases 查看版本与下载](https://github.com/younglily45o/Sportcam_Builder/releases)

如果发布页暂时没有适用于你平台的程序包，可以[从源码运行](#从源码运行)。

## Windows 快速开始

1. 在 Releases 的 **Assets** 中下载 `Sportcam-Builder-<版本>-windows-x64-setup.exe`，双击后在安装向导中选择目录。默认安装在 `%LOCALAPPDATA%\Programs\Sportcam Builder`，覆盖安装会带出上次选择的位置。在安装完成页，可以分别勾选「启动 Sportcam Builder」和「创建桌面快捷方式」，点击「完成」后生效。也可以从开始菜单打开编辑器。早期版本提供 ZIP，可解压后运行。
2. 点击 **New** 新建工程，或点击 **Open** 打开已有的 `.sqlite` 或 `.lvglp` 工程。也可以把工程文件拖入窗口。
3. 在 **Design → Widget box** 中拖一个控件到画布。拖动时，绿色边框标出松手后接收它的父控件。选中控件后，在 **Properties** 调整属性，在 **Styles** 设置外观。
4. 按 `Ctrl+S` 保存。点击 **Run** 在画布中试用控件，或选择 **导出 C… → 导出为 LVGL_SPORTCAM…**，选择代码和资源的导出目录。

退出编辑器或切换工程时会记住当前工程页面及工作区标签。开启「设置 → 常规 → 启动时打开上次工程」可在启动时直接恢复；关闭时，手动打开工程也会恢复位置。

安装目录中的 `sportcam-editor.exe` 提供图形编辑界面，`sportcam-builder.exe` 保留命令行和双击打开工程的入口。移动安装位置时，重新运行安装包并选择新目录，向导会更新开始菜单快捷方式，保留用户工程。

## 工程保存与交付

| 格式                   | 适用场景                                                                                               |
| ---------------------- | ------------------------------------------------------------------------------------------------------ |
| `.sqlite` 单文件工程 | 新建工程的默认格式。页面、语言表、图片和字体都保存在同一个文件中。换电脑时，复制这个文件即可继续编辑。 |
| `.lvglp` 目录工程    | 主清单、页面、语言表和素材分开存放，适合在 Git 中逐页比较改动。交付时复制整个工程目录。                |

**Save** 写回当前格式。要转换格式，点击 **另存为（Save as…）** 或按 `Ctrl+Shift+S`，先选择 **SQLite 单文件工程 (.sqlite)** 或 **目录工程 (.lvglp)**，再指定文件名。省略扩展名时会按所选格式补齐。可以覆盖已有的 `.sqlite` 或 `.lvglp` 工程。目录工程会替换本次保存的同名文件，保留目录中的其他文件。SQLite 已内置，无需另装数据库。

## 常用操作

- 在 **Layers** 中拖动控件可调整父子关系和顺序。右键选择 **Paste inside** 可粘贴为子控件，选择 **Paste as sibling** 可粘贴到同级。
- 在 **Resources** 导入图片和字体，点击图片缩略图可选中素材。`Shift` 连选，`Ctrl` 逐项多选，**Unregister** 批量取消登记并保留源文件。
- 在 **Languages** 编辑译文、字符串 ID 和字体槽。点击 **Export Excel…** 导出 `.xlsx`，编辑后用 **Import Excel / CSV…** 导入，按 `Ctrl+S` 保存到工程。仍可单独导出 CSV。
- 点击工具栏右侧的齿轮打开 **Settings**。在 **常规 → 外观** 选择浅色、深色或跟随系统，还可选择蓝、绿、紫、橙四种主题色。跟随系统时，界面随系统明暗变化，主题色会保留。工具栏太阳／月亮按钮可直接切换到固定的浅色或深色。常规设置还包括自动保存间隔、撤销历史上限和最近工程，偏好自动保存。
- 在 **设置 → 常规 → 界面语言** 可切换简体中文和 English，立即生效并记住选择。此项只控制编辑器界面。在 **设置 → 关于** 点击 **检查更新**，可与 GitHub Releases 上的最新正式版本比较；点击 **打开发布页** 即可前往下载。
- 打开工程后，在 **Settings → Display & project** 修改工程名、分辨率、色深或导入 XMC 调色板。点 **Back** 返回之前的工作页，按 `Ctrl+S` 保存工程参数。

## Excel 语言表

编辑工作簿的第一张工作表。首行是表头，A 列是字符串 ID，从 B 列起每种语言占一列。可增删或调整行列，导入时会替换工程中的 ID 和译文，并按语言名保留已有字体槽。ID 和语言列名均需唯一。需要保留前导零或以 `=` 开头的译文时，按文本填写；公式请先粘贴为值。

```powershell
.\sportcam-builder.exe language-export .\Camera.sqlite .\languages.xlsx
.\sportcam-builder.exe language-import .\Camera.sqlite .\languages.xlsx
```

## 工程目标版本

在 **新建工程 → 目标 LVGL 版本** 中选择 **LVGL 7 (Novatek)** 或 **LVGL 9.6**。目标版本随工程保存在 `.sqlite` 和 `.lvglp` 中，可在 **设置 → 显示与工程** 查看。无版本标记的旧工程按 LVGL 7 打开。命令行也可通过 `sportcam-builder new Camera.sqlite Camera 320 240 9.6` 创建工程。

LVGL 9.6 工程默认使用 16 bpp。全量导出后，将 `ui/` 下的 C 文件加入固件，把 `ui/include/` 及包含 `lvgl.h` 的目录加入头文件路径，在 `lv_conf.h` 启用所用控件。初始化显示后，用 `builder_screen_create` 创建页面，再调用 `lv_screen_load`。图片使用 ARGB8888，动画 GIF 需要启用 `LV_USE_GIF`。该目标提供 Menu、Scale、动画图片、Lottie 和富文本段，旧版的 Color picker、Gauge 和 Line meter 仅在 LVGL 7 工程中可添加。导出时跳过的旧版属性会列入 `EXPORT.txt`。桌面画布为编辑预览，最终显示取决于固件的 LVGL 主题和配置。

在 9.6 工程打开 **页面 → 添加页面 → 从官方示例创建**，输入控件名称或 API（例如 `lv_table`）筛选示例，选中后输入页面名并点击 **添加页面**。32 类控件各有一个可编辑示例，选中后会显示对应的官方 C 函数名。示例随编辑器离线提供，使用工程的默认页面色。动画帧、LVGL 标志和图像按钮素材可在 **Images** 中管理，同一示例重复添加会复用素材。[官方示例和属性对照](docs/lvgl96-examples.md)

在 9.6 工程的 **Widget box → Display** 添加控件，然后在 **Properties** 编辑内容。

| 控件     | 使用方法                                                                                                                                                 | 固件配置                                                                            |
| -------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| 动画图片 | 从已注册图片添加帧，用上下箭头排序，设置单轮时长和播放次数。次数为 0 时循环播放。                                                                        | `LV_USE_ANIMIMG`                                                                  |
| Lottie   | 导入自包含的 Lottie JSON，图片素材须嵌入 JSON。工程保存动画原文，导出时生成 C 数据。点击 **Run** 可播放桌面渲染器支持的动画效果。                  | `LV_USE_LOTTIE`、`LV_USE_THORVG`，按 SDK 配置矢量绘制、矩阵、浮点及 ThorVG 后端 |
| 富文本段 | 添加和排序文本段，分别设置字体、颜色、下划线或删除线。可设置首行缩进、最大行数、溢出处理和内容自适应高度。选择“继承”可添加覆盖值，重置后跟随控件样式。 | `LV_USE_SPAN`                                                                     |

## UIFlowLVGL 导出（LVGL 9.6）

打开 9.6 工程，选择 **导出 C… → 导出为 LVGL_SPORTCAM…**，指定输出目录即可。此入口也支持原版相机的 `UIFlowLVGL.lvglp` 及其 SQLite 副本。编辑器直接用 Rust 生成页面、图片、字体和语言表，可离线使用。命令行入口为：

```sh
sportcam-builder export Camera.sqlite output LVGL_SPORTCAM
```

输出目录中会生成 `LVGL_SPORTCAM/`。也可以直接选择已有的 `LVGL_SPORTCAM/` 合并导出。

- `UIFlowLVGL/<页面名>/` 中的 `<页面名>.c` 包含页面和控件创建代码，`<页面名>.h` 包含公共声明，有回调时生成 `<页面名>EventCallback.c`。可直接修改回调函数体；保留函数上方的标记，重复导出会补充新回调并保留已修改的实现。手写声明放在头文件的生成标记外。已有 SDK 的手写回调文件仍由业务代码维护。覆盖旧导出时，与本次生成内容逐字节一致的旧辅助文件会一并移除；内容有差异的旧文件保留，便于核对手工改动。
- `Resource/Images/`、`Resource/Fonts/`、`Resource/Languages/` 分别包含图片、字体和语言表。公共头文件 `builder_ui.h` 放在 `LVGL_SPORTCAM/` 根目录。
- 将根目录及包含 `lvgl.h` 的目录加入头文件路径，编译导出的 C 文件。手工列举源文件的 SDK 还需纳入 `UIFlowLVGL/builder_ui.c`、`Resource/Fonts/fonts.c`、`Resource/Languages/languages.c` 和项目对应的资源及页面。`Resource/Plugin/` 随工程导出；编译其中的 `lv_plugin_common.c`、`lv_plugin_menu.c` 和 `lv_ui_scale.c` 各一次。显示初始化后调用 `UIFlowLVGL()`，用 `lv_plugin_scr_open(页面变量, NULL)` 打开首页。使用 SDK 的设计文件再生成规则时，需同步设计源或调整规则，避免构建时覆盖页面。
- 从旧版导出迁移时，请先将 `firmware/UIFlowLVGL/` 中手改的回调、头文件及入口合并到新目录的 `UIFlowLVGL/`，再导出。编译时使用新目录中的文件，避免重复定义。

## LVGL 7 固件导出

C 代码和 BIN 字体均可重复导出到已有目录，只覆盖本次生成的同名文件。

**导出 C…** 可单独导出页面、图片、字体、调色板或语言表。导出完成后，查看输出目录中的 `EXPORT.txt`，核对字体缺字、资源转换和控件属性提示。工具箱中标为 **Requires newer LVGL** 的控件需要更高版本的 LVGL。

| 导出路径                                         | 内容                                                                     |
| ------------------------------------------------ | ------------------------------------------------------------------------ |
| `ui/include/builder_ui.h`                      | 页面和资源的公共接口                                                     |
| `ui/screens/`                                  | 页面创建入口 `builder_ui.c` 和各页面的 C 文件                          |
| `ui/images/`、`ui/fonts/`、`ui/languages/` | 图片数据、字体和译文查询表                                               |
| `firmware/<工程名>/`                           | 联咏 SDK 的工程入口                                                      |
| `firmware/<工程名>/<页面名>/`                  | 页面接口、实现及默认回调文件 `<页面名>EventCallback.c`（有回调时生成） |
| `firmware/Resource/`                           | 按工程和导出范围生成的 SDK 资源                                          |
| `EXPORT.txt`                                   | 本次导出统计、编译说明和提示                                             |

LVGL 7 全量固件导出包含 `firmware/Resource/Plugin/` 下的公共接口、菜单和对应的两个 C 源文件。

独立预览需递归编译 `ui/` 下的 C 文件，并将 `ui/include/` 加入头文件搜索路径。接入联咏 SDK 时，还要编译对应的 `firmware/` 源文件，加入 `firmware/` 头文件路径。使用生成的默认回调时，编译页面目录中的 `*EventCallback.c` 并定义 `BUILDER_DEFAULT_CALLBACKS=1`。从旧目录迁移时，先保留自行修改的回调，再从编译列表中移除 `firmware/default_callbacks/` 的旧文件，以免重复定义。

从 v0.1.0 的平铺目录迁移时，先全量导出到新目录，再更新固件构建的源码和头文件路径。之后可将单项导出按相对路径覆盖到同一工程的完整导出中。删除或重命名页面、资源后，重新全量导出可避免残留旧的 C 文件。

Windows 版也可从 PowerShell 执行导出。以下示例假设程序和工程文件位于当前目录，输出到 `camera-ui` 目录。

```powershell
.\sportcam-builder.exe inspect .\Camera.sqlite
.\sportcam-builder.exe export .\Camera.sqlite .\camera-ui
```

## 从源码运行

使用稳定版 Rust，在仓库根目录执行以下命令即可构建并启动编辑器。

```sh
cargo run --locked --release
```

发布版使用 `cargo build --locked --release --features split-editor` 构建两个可执行文件，放在同一目录即可运行。两个组件通过启动参数传递工程路径，共用工程读写和导出代码。

插件模板保存在 `assets/plugin/`。按目标 LVGL 版本选择模板。9.6 导出使用工程中的控件坐标和图片尺寸。需要按显示尺寸换算坐标时，调用 `lv_ui_scale_x/y`；设计宽高取自工程，显示宽高取自 LVGL 的默认显示器。应用可通过 `lv_plugin_set_string_lookup` 注册额外的字符串查询函数；回调返回的字符串应在使用期间保持有效。Plugin 使用 LVGL 的 Label、Button、Image、Imagebutton 和 Msgbox，在目标的 `lv_conf.h` 中启用这些控件。覆盖现有 SDK 目录时，同名插件源文件也会更新。

桌面界面使用 CPUI。其版权声明与许可证见 [CPUI-LICENSE.txt](assets/CPUI-LICENSE.txt)。

Lottie 桌面预览使用 rasterlottie，许可证见 [RASTERLOTTIE-LICENSE.txt](assets/RASTERLOTTIE-LICENSE.txt)。

## 8 位调色板

新建 LVGL 7 的 8 bpp 工程默认使用 [Sportcam RGB332](assets/Sportcam_RGB332.xmc)。它按红 3 位、绿 3 位、蓝 2 位独立生成 256 个颜色，并按 [MIT 许可证](LICENSE) 发布。Windows 安装目录内也提供这份 XMC 和许可证。

打开已有工程时使用工程保存的调色板。需要匹配旧设备的颜色索引时，可在新建工程时选择自己的 `.xmc` 文件，或在「设置 → 显示与工程」中导入。导入色表时保留文件中的颜色顺序。
