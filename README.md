# **Releases**

**Sportcam Builder** 是面向联咏相机固件的 LVGL 7 界面编辑器。你可以在桌面上设计页面、管理图片和多语言文本，再将工程导出为固件使用的 C 代码和资源。

[前往 GitHub Releases 查看版本与下载](https://github.com/younglily45o/Sportcam_Builder/releases)

如果发布页暂时没有适用于你平台的程序包，可以[从源码运行](#从源码运行)。

## Windows 快速开始

1. 在 Releases 中选择所需版本，在 **Assets** 下下载 Windows x64 程序。如果下载的是压缩包，先解压，再运行 `sportcam-builder.exe`。
2. 点击 **New** 新建工程，或点击 **Open** 打开已有的 `.sqlite` 或 `.lvglp` 工程。也可以把工程文件拖入窗口。
3. 在 **Design → Widget box** 中拖一个控件到画布。拖动时，绿色边框标出松手后接收它的父控件。选中控件后，在 **Properties** 调整属性，在 **Styles** 设置外观。
4. 按 `Ctrl+S` 保存。点击 **Run** 在画布中试用控件，或选择 **Export C… → Full project**，将代码和资源导出到新目录。

## 工程保存与交付

| 格式 | 适用场景 |
| --- | --- |
| `.sqlite` 单文件工程 | 新建工程的默认格式。页面、语言表、图片和字体都保存在同一个文件中。换电脑时，复制这个文件即可继续编辑。 |
| `.lvglp` 目录工程 | 主清单、页面、语言表和素材分开存放，适合在 Git 中逐页比较改动。交付时复制整个工程目录。 |

**Save** 写回当前格式。要转换格式，使用 **Save as…**，选择新的 `.sqlite` 文件，或在新建或空目录中指定 `.lvglp` 文件名。SQLite 已内置，无需另装数据库。

## 常用操作

- 在 **Layers** 中拖动控件可调整父子关系和顺序。右键选择 **Paste inside** 可粘贴为子控件，选择 **Paste as sibling** 可粘贴到同级。
- 在 **Resources** 导入图片和字体，点击图片缩略图可选中素材。`Shift` 连选，`Ctrl` 逐项多选，**Unregister** 批量取消登记并保留源文件。
- 在 **Languages** 编辑译文、字符串 ID 和字体槽。点击 **Export Excel…** 导出 `.xlsx`，编辑后用 **Import Excel / CSV…** 导入，按 `Ctrl+S` 保存到工程。仍可单独导出 CSV。
- 点击工具栏右侧的太阳或月亮切换浅色、深色主题。编辑器会记住选择。

## Excel 语言表

编辑工作簿的第一张工作表。首行是表头，A 列是字符串 ID，从 B 列起每种语言占一列。可增删或调整行列，导入时会替换工程中的 ID 和译文，并按语言名保留已有字体槽。ID 和语言列名均需唯一。需要保留前导零或以 `=` 开头的译文时，按文本填写；公式请先粘贴为值。

```powershell
.\sportcam-builder.exe language-export .\Camera.sqlite .\languages.xlsx
.\sportcam-builder.exe language-import .\Camera.sqlite .\languages.xlsx
```

## LVGL 7 固件导出

**Export C…** 支持全量导出，也可单独导出页面、图片、字体、调色板或语言表。导出完成后，查看输出目录中的 `EXPORT.txt`，核对字体缺字、资源转换和控件属性提示。工具箱中标为 **Requires newer LVGL** 的控件需要更高版本的 LVGL。

| 导出路径 | 内容 |
| --- | --- |
| `ui/include/builder_ui.h` | 页面和资源的公共接口 |
| `ui/screens/` | 页面创建入口 `builder_ui.c` 和各页面的 C 文件 |
| `ui/images/`、`ui/fonts/`、`ui/languages/` | 图片数据、字体和译文查询表 |
| `firmware/<工程名>/` | 联咏 SDK 的工程入口 |
| `firmware/<工程名>/<页面名>/` | 页面接口、实现及默认回调文件 `<页面名>EventCallback.c`（有回调时生成） |
| `firmware/Resource/` | 按工程和导出范围生成的 SDK 资源 |
| `EXPORT.txt` | 本次导出统计、编译说明和提示 |

独立预览需递归编译 `ui/` 下的 C 文件，并将 `ui/include/` 加入头文件搜索路径。接入联咏 SDK 时，还要编译对应的 `firmware/` 源文件，加入 `firmware/` 头文件路径并定义 `BUILDER_NOVATEK_API`。使用生成的默认回调时，编译页面目录中的 `*EventCallback.c` 并定义 `BUILDER_DEFAULT_CALLBACKS=1`。从旧目录迁移时，先保留自行修改的回调，再从编译列表中移除 `firmware/default_callbacks/` 的旧文件，以免重复定义。

从 v0.1.0 的平铺目录迁移时，先全量导出到新目录，再更新固件构建的源码和头文件路径。之后可将单项导出按相对路径覆盖到同一工程的完整导出中。删除或重命名页面、资源后，重新全量导出可避免残留旧的 C 文件。

Windows 版也可从 PowerShell 执行导出。以下示例假设程序和工程文件位于当前目录，输出目录 `camera-ui` 尚未创建。

```powershell
.\sportcam-builder.exe inspect .\Camera.sqlite
.\sportcam-builder.exe export .\Camera.sqlite .\camera-ui
```

## 从源码运行

使用稳定版 Rust，在仓库根目录执行以下命令即可构建并启动编辑器。

```sh
cargo run --locked --release
```

桌面界面使用 CPUI。其版权声明与许可证见 [CPUI-LICENSE.txt](assets/CPUI-LICENSE.txt)。
