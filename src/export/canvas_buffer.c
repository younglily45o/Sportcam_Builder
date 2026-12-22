// Each LVGL canvas owns its drawing buffer for the lifetime of the object.
typedef struct {
    lv_canvas_ext_t canvas;
    lv_signal_cb_t original_signal;
    lv_color_t *pixels;
} builder_canvas_ext_t;

static lv_res_t builder_canvas_signal(lv_obj_t *obj, lv_signal_t signal, void *param)
{
    builder_canvas_ext_t *ext = lv_obj_get_ext_attr(obj);
    void *pixels = signal == LV_SIGNAL_CLEANUP ? ext->pixels : NULL;
    if (pixels) lv_img_cache_invalidate_src(lv_canvas_get_img(obj));
    lv_res_t result = ext->original_signal(obj, signal, param);
    if (pixels) lv_mem_free(pixels);
    return result;
}

static bool builder_canvas_init(lv_obj_t *obj, lv_coord_t width, lv_coord_t height, lv_color_t fill)
{
    lv_color_t *pixels = lv_mem_alloc((size_t)width * height * sizeof(*pixels));
    if (!pixels) return false;
    lv_img_cache_invalidate_src(lv_canvas_get_img(obj));
    builder_canvas_ext_t *ext = lv_obj_allocate_ext_attr(obj, sizeof(*ext));
    if (!ext) {
        lv_mem_free(pixels);
        return false;
    }
    ext->pixels = pixels;
    ext->original_signal = lv_obj_get_signal_cb(obj);
    // Rebind the image descriptor after the extended attributes may have moved.
    lv_canvas_set_buffer(obj, pixels, width, height, LV_IMG_CF_TRUE_COLOR);
    lv_obj_set_signal_cb(obj, builder_canvas_signal);
    lv_canvas_fill_bg(obj, fill, LV_OPA_COVER);
    return true;
}
