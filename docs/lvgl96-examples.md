# LVGL 9.6 控件示例

在 **设置 → 显示与工程** 查看当前工程的目标版本。9.6 工程的 **页面 → 添加页面 → 从官方示例创建** 会按下表生成普通页面和控件，可在 Layers、Properties 和 Styles 中继续编辑。

| 控件 | 上游示例（v9.6.0） | 可查看和编辑的内容 |
| --- | --- | --- |
| 动画图像 | [lv_example_animimg_play](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/animimg/lv_example_animimg_play.c) | 三张图片的顺序、循环时长、播放次数 |
| 圆弧 | [lv_example_arc_set_angles](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/arc/lv_example_arc_set_angles.c) | 按数值与范围控制指示弧，或直接设置角度；支持弧线样式 |
| 进度条 | [lv_example_bar_value_range](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/bar/lv_example_bar_value_range.c) | 正负区间、当前值、方向、子标签 |
| 按钮 | [lv_example_button_basic](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/button/lv_example_button_basic.c) | 两种尺寸、子标签、状态样式 |
| 矩阵按钮 | [lv_example_buttonmatrix_map](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/buttonmatrix/lv_example_buttonmatrix_map.c) | 三行九键的映射、按钮相对宽度 |
| 日历 | [lv_example_calendar_basic](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/calendar/lv_example_calendar_basic.c) | 今天、显示月份、箭头或下拉标题栏 |
| 画布 | [lv_example_canvas_rectangle](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/canvas/lv_example_canvas_rectangle.c) | 填充背景和矩形绘制列表；每个矩形可设位置、圆角、边框和轮廓 |
| 图表 | [lv_example_chart_series](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/chart/lv_example_chart_series.c) | 两条不同量纲的曲线、点数、主次 Y 轴范围，每条序列选择 Y 轴、颜色和数据点 |
| 复选框 | [lv_example_checkbox_text](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/checkbox/lv_example_checkbox_text.c) | 单行和多行文字、选中及禁用状态 |
| 下拉列表 | [lv_example_dropdown_text](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/dropdown/lv_example_dropdown_text.c) | 选项、选中项、固定按钮文字 |
| 图像 | [lv_example_image_src](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/image/lv_example_image_src.c) | 内置官方 LVGL 标志、图源和偏移 |
| 图像按钮 | [lv_example_imagebutton_transition](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/imagebutton/lv_example_imagebutton_transition.c) | 释放状态的左、中、右三段图源、按下时的宽度与过渡时长 |
| 键盘 | [lv_example_keyboard_textarea](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/keyboard/lv_example_keyboard_textarea.c) | 键盘模式、关联文本框；可在运行预览中输入 |
| 标签 | [lv_example_label_set_text_newline](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/label/lv_example_label_set_text_newline.c) | 单行、多行、段间空行、对齐 |
| 指示灯 | [lv_example_led_brightness](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/led/lv_example_led_brightness.c) | 同色三个亮度，可分别调整颜色与亮度 |
| 线条 | [lv_example_line_points](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/line/lv_example_line_points.c) | 五点折线、线宽、颜色与圆角线端 |
| 列表 | [lv_example_list_sections](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/list/lv_example_list_sections.c) | 分组标题、列表按钮、图标和文字 |
| Lottie | [lv_example_lottie_from_data](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/lottie/lv_example_lottie_from_data.c) | 动画文件和渲染区域 |
| 菜单 | [lv_example_menu_sub_page](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/menu/lv_example_menu_sub_page.c) | 菜单项与子页文字；填写子页文字会建立导航 |
| 消息框 | [lv_example_msgbox_modal](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/msgbox/lv_example_msgbox_modal.c) | 标题、正文、关闭按钮和底部操作按钮 |
| 滚轮 | [lv_example_roller_options](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/roller/lv_example_roller_options.c) | 星期选项、可见行、选中项、普通或循环模式 |
| 标尺 | [lv_example_scale_range](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/scale/lv_example_scale_range.c) | 数值范围、主次刻度、刻度长度和标签 |
| 滑动条 | [lv_example_slider_value_range_orientation](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/slider/lv_example_slider_value_range_orientation.c) | 横向、纵向、数值范围和当前值 |
| 富文本 | [lv_example_span_styling](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/span/lv_example_span_styling.c) | 五段文字及其字体、颜色、装饰、缩进和溢出方式 |
| 微调框 | [lv_example_spinbox_value](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/spinbox/lv_example_spinbox_value.c) | 位数、初值、范围和步长 |
| 环形加载器 | [lv_example_spinner_basic](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/spinner/lv_example_spinner_basic.c) | 两种周期和弧长、指示弧样式 |
| 开关 | [lv_example_switch_state](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/switch/lv_example_switch_state.c) | 开、关及两种禁用状态 |
| 表格 | [lv_example_table_rows_columns](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/table/lv_example_table_rows_columns.c) | 行列数和指定坐标的单元格文字（行列从 0 起） |
| 选项卡 | [lv_example_tabview_basic](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/tabview/lv_example_tabview_basic.c) | 三页标题、当前页、各页子标签 |
| 文本框 | [lv_example_textarea_placeholder](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/textarea/lv_example_textarea_placeholder.c) | 单行模式、占位文字及初始内容 |
| 平铺视图 | [lv_example_tileview_l_shape](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/tileview/lv_example_tileview_l_shape.c) | L 形三页的坐标、所属控件、可滑方向；方向用 Top、Bottom、Left、Right 和竖线组合 |
| 窗口 | [lv_example_win_toolbar](https://github.com/lvgl/lvgl/blob/v9.6.0/examples/widgets/win/lv_example_win_toolbar.c) | 标题、工具栏按钮图标、宽度、标题前后位置与内容区 |

模板将上游布局转换为可拖放的位置和尺寸。消息框放在项目页面内，随页面释放。上游用于打印日志的点击回调可在工程中绑定自己的处理函数。画布使用桌面渲染器预览，固件的字体、主题和过渡效果以 LVGL 的实际绘制为准。

LVGL 9.6 已将 List、Menu 和 Window 标记为弃用。对应模板继续调用这三个控件的 9.6 API，编译时会看到弃用提示。

导出后需在目标 SDK 的 `lv_conf.h` 中启用所使用的控件。日历标题栏还需要 `LV_USE_CALENDAR_HEADER_ARROW` 或 `LV_USE_CALENDAR_HEADER_DROPDOWN`，Lottie 需要相应的矢量和 ThorVG 配置。
