#ifndef LV_UI_SCALE_H
#define LV_UI_SCALE_H

#include "lvgl.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Explicit conversions between project pixels and the active display. */
int32_t lv_ui_scale_x(int32_t value);
int32_t lv_ui_scale_y(int32_t value);
int32_t lv_ui_design_x(int32_t value);
int32_t lv_ui_design_y(int32_t value);
const void *lv_ui_image(const void *source);

#define LV_UI_X(v) lv_ui_scale_x(v)
#define LV_UI_Y(v) lv_ui_scale_y(v)
#define LV_UI_DESIGN_X(v) lv_ui_design_x(v)
#define LV_UI_DESIGN_Y(v) lv_ui_design_y(v)
#define LV_UI_RADIUS(v) ((v) == LV_RADIUS_CIRCLE ? LV_RADIUS_CIRCLE : LV_UI_Y(v))

#ifdef __cplusplus
}
#endif
#endif
