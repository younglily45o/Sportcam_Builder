#ifndef SPORTCAM_BUILDER_UI_H
#define SPORTCAM_BUILDER_UI_H
#include "lvgl.h"
#ifdef __cplusplus
extern "C" {
#endif

#if LVGL_VERSION_MAJOR != 9 || LVGL_VERSION_MINOR != 6
#error This_project_requires_LVGL_9_6
#endif

typedef struct {
    lv_event_cb_t (*event)(const char *callback_name);
    void (*created)(const char *screen_name, const char *widget_name, lv_obj_t *object);
    const lv_font_t *(*font)(const char *font_name);
    lv_obj_t *(*screen)(void);
} builder_hooks_t;

lv_obj_t *builder_screen_create(const char *name, const char *language, const builder_hooks_t *hooks);
const lv_image_dsc_t *builder_image(const char *name);
const lv_image_dsc_t *builder_button_frame(const char *name);
const lv_font_t *builder_font(const char *name, const builder_hooks_t *hooks);
const char *builder_text(const char *language, const char *id, const char *fallback);
const char *builder_language_font(const char *language, const char *string_id, unsigned type);
#ifdef __cplusplus
}
#endif
#endif
