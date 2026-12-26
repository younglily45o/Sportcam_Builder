#include "lv_ui_layout.h"
#include <stdint.h>

static int32_t convert(int32_t value, int32_t from, int32_t to)
{
    if (from <= 0 || to <= 0 || from == to) return value;
    int64_t pixels = ((int64_t)value * to + (value < 0 ? -from / 2 : from / 2)) / from;
    if (pixels > INT32_MAX) return INT32_MAX;
    if (pixels < INT32_MIN) return INT32_MIN;
    return (int32_t)pixels;
}

static int32_t display_width(void)
{
    lv_display_t *display = lv_display_get_default();
    return display ? lv_display_get_horizontal_resolution(display) : LV_UI_DESIGN_WIDTH;
}

static int32_t display_height(void)
{
    lv_display_t *display = lv_display_get_default();
    return display ? lv_display_get_vertical_resolution(display) : LV_UI_DESIGN_HEIGHT;
}

int32_t lv_ui_scale_x(int32_t value) { return convert(value, LV_UI_DESIGN_WIDTH, display_width()); }
int32_t lv_ui_scale_y(int32_t value) { return convert(value, LV_UI_DESIGN_HEIGHT, display_height()); }
int32_t lv_ui_design_x(int32_t value) { return convert(value, display_width(), LV_UI_DESIGN_WIDTH); }
int32_t lv_ui_design_y(int32_t value) { return convert(value, display_height(), LV_UI_DESIGN_HEIGHT); }

/* Image assets already carry their project dimensions. */
const void *lv_ui_image(const void *source) { return source; }
