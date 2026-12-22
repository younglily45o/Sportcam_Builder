# Sportcam Builder

用于打开、编辑和导出联咏 LVGLBuilder 工程的 Rust 桌面程序。兼容性参考为当前仓库的 Windows LVGLBuilder v2.00.6，其 EXE 的 SHA-256 为 `f8266950b03a4509243ca9856332cd1f3d00dedc0152e0c66b6ebe0c016b9a20`。

实现依据包括该 EXE 的 Qt 元对象、工程 I/O 调用、原版编辑器实际保存的控件数据、相同输入下的 C 导出，以及 Novatek LVGL 7 SDK 的运行结果。桌面窗口、控件树、属性面板、文件选择器和交互画布采用 CPUI 0.4.0，画布通过 CPUI 的软件渲染器绘制。桌面新建工程默认保存为单个 `.sqlite` 文件。编辑器也支持原版的 `.lvglp` 目录工程、`.lvglscr` 页面和 `.lvgllang` 语言表。

## 运行

在本目录下使用稳定版 Rust 工具链，本次构建使用 Rust 1.99.1。Windows 可直接运行编译好的 `sportcam-builder.exe`，点击 **Open** 选择工程主文件，也可以把 `.sqlite` 或 `.lvglp` 拖入编辑器。

```sh
cargo build --locked --release
cargo run --locked --release -- ../LVGL_SPORTCAM/UIFlowLVGL.lvglp
```

Linux 主机已安装 MinGW-w64 时，可以交叉构建 Windows x64 版本。

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
```

交叉构建的程序位于 `target/x86_64-pc-windows-gnu/release/sportcam-builder.exe`。CLI 可以单独编译，命令为 `cargo build --locked --release --no-default-features`。仅 CLI 构建不链接 CPUI。框架的版权声明和许可证见 [CPUI-LICENSE.txt](assets/CPUI-LICENSE.txt)。

构建脚本从本仓库的 `../LVGLBuilder.exe` 读取 v2.00.6 附带的五份固件 C/H 模板，校验解压长度和 CRC 后打入 Rust 可执行文件。原 EXE 在其他目录时，可以设置构建环境变量 `LVGLBUILDER_V2_EXE`。单独复制 Rust 源码构建时，桌面编辑和 C 导出仍可使用，固件插件运行库由 SDK 提供。

## 从原版行为到 Rust 模块

| v2.00.6 证据                                                              | Rust 实现                                                                 |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| 打开、保存两个 Qt 槽，`QFile`、`QJsonDocument` 和页面、语言文件名模式 | `src/project.rs` 管理多文件读写、资源路径、写回和另存                   |
| 原版鼠标创建并保存的 29 类控件，包含 64、65、66 等动态部件 ID             | `src/widget_catalog.rs` 保存创建默认值，`src/editing.rs` 维护树和层级 |
| 原版语言导入与导出、`lv_font_conv` 调用参数、XMC 索引值                 | `src/language.rs`、`src/fontbin.rs`、`src/palette.rs`               |
| 同一工程经原版 Export All 和五个分项菜单产生的 C、SDK 实际读取的资源表    | `src/export/` 生成页面、资源、固件注册表、事件接口及功能诊断            |
| Qt 编辑器打开 Rust 产物的结果，及两套生成 C 的 LVGL 帧缓冲                | `tools/check_roundtrip.py`、`tools/compare_lvgl.py`                   |

## 工程编辑

| 入口              | 操作                                                                                                                                                                                                 |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Design            | 新建和选择页面。Widget box 按 Display、Input、Layout 分组，可按名称搜索。单击选中控件类型，双击直接创建，也可拖到画布指定位置。右侧 Layers 按树形显示当前页面的控件，Properties 和 Styles 用于编辑属性和样式 |
| Run               | 在画布内测试控件的临时交互状态。需要检查真实 LVGL 绘制时，使用下文的 SDK 预览                                                                                                                        |
| Resources         | 导入图片和字体，在 Images 列表查看缩略图。选择资源后可在属性和值列表中修改登记信息，也可导出字体 BIN                                                                                                 |
| Languages         | 编辑译文，管理语言、字符串 ID 和字体槽，导入或导出带双引号及换行的 CSV                                                                                                                               |
| Display & project | 设置显示尺寸、色深和 XMC 调色板，设置自动保存间隔与撤销历史长度                                                                                                                                      |

设计窗口较窄时，侧栏顶部可在 **Widgets**（工具箱）、**Layers**（图层）和 **Inspector**（属性与样式）之间切换。拉宽窗口后会恢复三栏，当前选择的控件会保留。

在 **Resources → Images** 中，单击图片行或缩略图可选中一项，按住 `Shift` 点击另一行可连续选择，按住 `Ctrl` 点击可逐项加选或取消。点击 **Unregister** 批量取消所选图片的工程登记，原图文件保留。一次 `Ctrl+Z` 可撤销整批操作。

点击工具栏右侧的太阳图标切换为浅色，点击月亮图标切回深色。选择立即生效并记入当前用户的设置，下次打开编辑器时自动恢复。

**Save** 写回打开的格式。**Save as** 可指定新的 `.sqlite` 文件，或在新建或空目录中指定 `.lvglp` 主文件。两种格式互转时，保留主清单中的页面顺序和资源引用。单独的工程目录还会保留未注册页面和源素材。为避免把临近工具或其他工程一起复制，混合目录按所属清单和资源进行复制。保存前会检查打开后发生的外部修改。

SQLite 工程把清单、页面、语言表和素材按相对路径存入数据库。打开时在系统临时目录展开工作副本，供画布、字体和导出器读取，正常关闭后清理。保存时仅将变化的文档和新导入的资源写入同一个事务。如果另一编辑器已经保存了此文件，会提示冲突。原版 Qt 编辑器使用另存出的 `.lvglp` 目录工程。

```bash
sportcam-builder copy LVGL_SPORTCAM/UIFlowLVGL.lvglp UIFlowLVGL.sqlite
sportcam-builder inspect UIFlowLVGL.sqlite
sportcam-builder copy UIFlowLVGL.sqlite restored/UIFlowLVGL.lvglp
```

所有 29 种可在 v2.00.6 工具箱中创建的控件，都取自原版新建、拖入控件并保存产生的样本。控件类名、默认尺寸、样式部件和状态来自这些样本，其中键盘和线性仪表使用原版的 `lv_kb` 和 `lv_lmeter`。原文件中的额外 JSON 属性会随工程保留。

### 控件与 LVGL 7 兼容性

对照 [LVGL master 控件索引](https://lvgl.100ask.net/master/details/widgets/index.html)，32 个控件条目中有 27 个可用当前联咏 LVGL 7 SDK 导出。Widget box 另保留 LVGL 7 的 Container、Page、Color picker、Gauge 和 Line meter，共可创建 32 种控件。索引中的 New Widget 是自定义控件开发指南。

| 工具箱分组 | 对应文档中的控件 |
| --- | --- |
| Display | Arc、Bar、Calendar、Canvas、Chart、Image、Label、LED、Line、Message box、Spinner |
| Input | Button、Button Matrix、Check box、Dropdown、Image button、Keyboard、Roller、Slider、Spinbox、Switch、Text area |
| Layout | List、Table、Tabview、Tile view、Window |
| Requires newer LVGL | Animation Image、Lottie、Menu、Scale、Span。可以搜索和查看名称，当前 SDK 缺少对应构造函数 |

**Canvas** 的像素宽高取自 Geometry（每边 1–2047），在 Properties 中选择 `fill color`。导出后每个实例持有独立的真彩色绘图缓冲区，占用宽 × 高 × `sizeof(lv_color_t)` 字节，随控件销毁释放。可在应用的控件创建回调中使用 LVGL 7 的 Canvas 绘图 API。

**Tile view** 的 `tile columns`、`tile rows` 定义矩形网格，`active x`、`active y` 从 0 开始。每页大小等于控件的 Geometry。例如宽 160、两列时，第二页子控件的 x 从 160 开始。切到目标页后，拖到 Tile view 的空白内容区即可将新控件放在该页。Run 中滑动可切换相邻页。可设置切页动画时长和边缘反馈。

**Window** 支持标题、标题栏高度和滚动条，子控件坐标相对于内容区。Styles 可分别编辑背景、标题栏、可滚动内容和滚动条。**Spinbox** 可设置取值范围、当前值、位数、小数点位置、步长和循环。Dropdown 与 Roller 的 `selected` 是从 0 开始的初始选项索引。

Styles 还可设置 Arc 的 KNOB、Check box 的 BULLET、Message box 的 BTN_BG 和 BTN。**Pattern → pattern_image** 可从已登记的图片选择图案。**Transition → transition_path** 提供七种 LVGL 7 曲线，配合过渡属性和时间生效。SDK 渲染结果可用下文的宿主预览核对。

**Properties** 按 `Property / Value` 两列显示属性。标签的对齐、字体类型和长文本模式可以直接下拉选择。**Styles** 先选部件和状态，再展开 Background、Border、Text 等分组。点击 `Inherited` 可为当前部件和状态设置值，点击行末的复位按钮可清除这项设置。

在 **Design → Widget box → Layout** 中将 **Table** 拖到画布，选中后在右侧 **Properties** 中设置 **Rows**（行数）和 **Columns**（列数）。例如 4 行 3 列会显示 12 个格子。新表默认为 3 行 3 列，旧工程缺少行列字段时显示为 0，可直接填写。当前 Novatek SDK 支持最多 11 列。画布按外框均分网格，导出的 LVGL 7 表格按字体、内容和样式计算实际行高。

从 **Widget box** 拖入新控件时，落在已有控件的可见区域会成为它的子控件，重叠时以最上层为准。拖动期间，薄荷绿色边框标出松手后接收新控件的父控件。拖到屏幕空白处时，边框沿屏幕显示，松手会创建顶层控件。双击工具箱条目会在当前选中控件的同级创建。勾选 **Add inside selection** 时，双击会在选中控件内创建。创建后可直接在 Layers 查看新控件，或按 `Ctrl+Z` 撤销。

在设计页选中控件后，`Ctrl+C` 复制控件及其子控件，`Ctrl+V` 将副本粘贴到同级，勾选 **Add inside selection** 可粘贴到选中控件内部。`Delete` 删除当前选中的控件，`Ctrl+Z` 撤销。输入框获得焦点时，复制、粘贴和删除作用于文本。

选中控件后，拖动画布选框四角可同时调整宽高，拖动四边中点可单独调整宽或高。对侧边缘保持固定，拖动选框内部可移动控件。松开鼠标后，一次拖动可用一次 `Ctrl+Z` 撤销。

在 **Layers** 中右键控件，选择 **Copy** 复制整棵子树，或选择 **Cut**（`Ctrl+X`）将它剪切到控件剪贴板。右键目标控件，选 **Paste inside** 放到它下面，选 **Paste as sibling** 则放到它的同级末尾。右键页面名选 **Paste to screen** 可放回顶层。粘贴保留控件的局部坐标，遇到重名会自动改名。剪切和粘贴各可单独撤销。

在 **Layers** 中按住控件名拖动。拖到目标行中部可成为其子控件，拖到上沿或下沿可插到目标同级的前面或后面，拖到页面名可回到顶层。移动会带上全部子控件，并换算相对坐标以保持画布位置。新父控件的边界决定子控件的可见区域。

支持原版菜单的快捷键 `Ctrl+F` 新建、`Ctrl+W` 打开、`Ctrl+S` 保存和 `Ctrl+E` 全量导出，也可使用 `Ctrl+N` 新建和 `Ctrl+O` 打开。

## 代码和资源导出

```sh
cargo run --release -- inspect ../LVGL_SPORTCAM/UIFlowLVGL.lvglp
cargo run --release -- export ../LVGL_SPORTCAM/UIFlowLVGL.lvglp ./camera-ui-out
cargo run --release -- export ../LVGL_SPORTCAM/UIFlowLVGL.lvglp ./camera-images images
```

全量和分项导出均选择新的输出目录。分项名称为 `screens`、`images`、`fonts`、`palette` 和 `languages`。C 输出中的 `EXPORT.txt` 记录该工程的字体、资源及属性诊断。

- 独立 LVGL 调用入口为 `builder_screen_create(screen_name, language, hooks)`。应用通过 hooks 提供回调、字体或控件句柄接收函数。
- `firmware/` 提供联咏页面工厂、控件句柄、回调、语言资源注册和资源 ID。编译时定义 `BUILDER_NOVATEK_API`，链接 SDK 的 LVGL。仓库内构建的程序会在全量导出时生成 `firmware/Resource/Plugin/`，其中两个 C 文件和三个头文件与原版逐字节一致。SDK 已编入相同插件时，仅链接一份。已有固件可直接链接自己的回调。新工程可用 `-DBUILDER_DEFAULT_CALLBACKS=1` 编译 `firmware/default_callbacks/` 下的逐屏模板，为所有声明的回调提供实现。默认页面回调收到非 Enter 按键时等待松键，控件回调预留给应用填写。
- C 字体生成默认使用 Rust 光栅器。设置环境变量 `LV_FONT_CONV` 后，C 导出也可以使用原工具依赖的字体转换器，按工程设置输出压缩和 kerning。本例的四组字体均实测通过外部转换和 SDK 编译。需要原工具使用的 BIN 格式时，安装 `lv_font_conv` 后运行 `sportcam-builder font-bins PROJECT.lvglp NEW_DIR`。也可将 `LV_FONT_CONV` 设置为转换器的绝对路径或其 JavaScript 入口。JavaScript 入口通过 Node.js 启动。
- 字体转换器 1.5.3 在此次原版对照中遇到字形为空的区间时，会使四组工程字体转换失败。Rust 的 BIN 路径会跳过所选字体中完全没有字形的区间，并报告数量。其他已覆盖的字符继续导出。

## 真实 SDK 预览

在 Linux 主机上提供 Novatek SDK 路径。脚本将工程导出至临时目录，用主机 C 编译器构建 SDK 的 LVGL 和当前工程的 C 输出。PNG 保存 RGBA 帧缓冲，PPM 保存 RGB。交互窗口使用 X11，适用于验证 LVGL 控件的真实点击和绘制行为。

```sh
python3 tools/preview_lvgl.py ../LVGL_SPORTCAM/UIFlowLVGL.lvglp \
  --sdk /path/to/novatek-sdk --screen UIFlowMovie --language EN \
  --builder target/release/sportcam-builder --output movie.png

python3 tools/preview_lvgl.py ../LVGL_SPORTCAM/UIFlowLVGL.lvglp \
  --sdk /path/to/novatek-sdk --screen UIFlowMovie --interactive
```

## 校验

```sh
cargo test --locked
python3 tools/check_roundtrip.py ../LVGL_SPORTCAM/UIFlowLVGL.lvglp \
  --builder target/release/sportcam-builder
```

为后一个命令添加 `--ref-export /path/to/vendor-export`，可以比较原版 **Export All** 的公共符号和 ID。脚本使用临时副本。以下数据来自本仓库内的 SPORTCAM 工程。

| 对照项        | 实测结果                                                                                                                                                                                                                                                                                                                       |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 工程完整复制  | 356 个文件路径及 SHA-256 全部一致。其中 23 个注册页面有 398 个控件，另有 5 个未注册页面                                                                                                                                                                                                                                        |
| 编辑后互开    | 在 Rust 中改页面底色并另存，原版 v2.00.6 在 Wine 下重新打开，画布显示修改后的 RGB 值                                                                                                                                                                                                                                           |
| CPUI 桌面读写 | Linux 原生程序和 Windows x64 程序（Wine 10）都用系统文件选择器打开了 SPORTCAM 副本。修改回调后按 Ctrl+S，两个副本各只有对应页面的文件内容发生变化                                                                                                                                                                              |
| Rust 测试     | Linux 和 Wine 10 下的 Windows x64 均通过 59 项桌面及核心测试，覆盖样式编辑、图层拖放、跨父级坐标换算、八个方向调整大小和保存。仅启用 CLI 时通过 33 项测试                                                                                                                                                                      |
| 原版固件接口  | 23 个页面句柄、23 个工厂、398 个控件句柄、73 个事件声明、699 个资源 ID 及 307 个图片符号一致                                                                                                                                                                                                                                   |
| 图片和调色板  | 307 张图的 RAW、8、16、24、32 位分支共 1,535 段逐字节一致。另一个 8 位探针工程的 256 个 ARGB 表项也一致                                                                                                                                                                                                                        |
| 语言          | 28 个语言列、364 个 ID、10,192 条 UTF-8 译文及每条记录的 size 均与原版一致。原版对引号和反斜杠加斜杠的组合采用转义后的字节数，固件适配层在字符串结束处补零以容纳该长度                                                                                                                                                         |
| 生成代码      | SPORTCAM 全量导出含 108 个 C 编译单元。Rust 生成的 106 个单元（含 23 份回调模板）通过宿主 GCC 和 ARM Cortex-A9 GCC 的 `-Wall -Wextra -Werror` 检查。两个原版插件源文件在 ARM GCC 10.4 上有一处原有的枚举转换警告。宿主机实测了应用提供回调和启用默认模板两种链接方式，验证了 76 处绑定和全部 23 屏的打开、切中文、刷新与关闭 |
| 控件目录      | 32 种工具箱控件在同一页面保存、重开、导出，在 V29B SDK 宿主预览中完成绘制。另用嵌套窗口和 Tile view 样例重复创建、删除 50 个页面实例，验证 Canvas 缓冲区隔离及释放后可用堆大小稳定                                                                                                                                                                                                                |

### 画面对照

使用同一份 Novatek LVGL 7.11.0，对原版和 Rust 导出的 C 分别渲染。每种语言比较 23 个页面的初始画面，每页 727,040 个 RGBA 像素。应用事件回调在对照时留空。

| 字体条件                                                     | 英文 EN                                              | 简体中文 CHS                                         |
| ------------------------------------------------------------ | ---------------------------------------------------- | ---------------------------------------------------- |
| 各用自己的工程字体输出，原版的四组字体转换失败并使用回退字体 | 12/23 页完全一致，49,900 个像素有差异，99.7016% 一致 | 12/23 页完全一致，45,995 个像素有差异，99.7249% 一致 |
| 两边使用相同的 Montserrat 16 回退字体                        | 23/23 页完全一致                                     | 23/23 页完全一致                                     |

两个 CSV 保存了各页的像素总数、差异数和可见区域差异数。[工程字体对照](verification/sportcam-project-fonts.csv) · [相同字体对照](verification/sportcam-same-fonts.csv)

```sh
python3 tools/compare_lvgl.py ../LVGL_SPORTCAM/UIFlowLVGL.lvglp \
  --sdk /path/to/novatek-sdk --reference /path/to/vendor-export \
  --language EN --language CHS --output project-fonts.csv

python3 tools/compare_lvgl.py ../LVGL_SPORTCAM/UIFlowLVGL.lvglp \
  --sdk /path/to/novatek-sdk --reference /path/to/vendor-export \
  --language EN --language CHS --match-montserrat16 --output same-fonts.csv
```

桌面即时画布使用 Rust 绘制，主题、字体度量、动画和复杂组合控件仍可能与 Qt 预览不同。默认 Rust 字体光栅器省略 hinting、kerning 和原版压缩编码，可通过 `LV_FONT_CONV` 使用外部转换后端。上述逐像素结果覆盖 SDK 的初始画面。Windows 桌面验证使用 Wine 10，ARM 导出物已交叉编译，尚未在相机上运行。

目前可验证的固件布局是 SPORTCAM 的分层导出。原 EXE 中带有 `Homologous Export` 字符串，实测 File 菜单及 Export Optional 子菜单提供全量和上述五种分项，尚无另一种布局的样本。资源读写覆盖本地工程、绝对路径和所引用的工程外文件，UNC 网络共享路径尚未支持。

GIF 图片控件保留原始动画数据，依赖启用了 GIF 的 Novatek LVGL 7.11.2+。图片按钮的状态图使用 GIF 首帧。这个选择已在 SDK 7.11.0 验证，测试按钮显示的 120 个像素与来自同一帧的 PNG 一致。所给 Windows 原版在相同 GIF 样本上报告了图片加载失败，原版动画播放效果尚无对照。
