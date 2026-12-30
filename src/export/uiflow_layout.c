
lv_obj_t *UIFlow_CreateContainer(lv_obj_t *parent)
{
    lv_obj_t *obj = lv_obj_create(parent);
    if (obj) {
        lv_obj_set_style_pad_all(obj, 0, LV_PART_MAIN);
        lv_obj_set_style_border_width(obj, 0, LV_PART_MAIN);
        lv_obj_set_scrollable(obj, false);
    }
    return obj;
}

lv_obj_t *UIFlow_CreatePage(lv_obj_t *parent)
{
    lv_obj_t *page = UIFlow_CreateContainer(parent);
    if (!page) return NULL;
    lv_obj_set_scrollable(page, true);
    lv_obj_t *content = UIFlow_CreateContainer(page);
    if (!content) {
        lv_obj_delete(page);
        return NULL;
    }
    lv_obj_remove_style_all(content);
    lv_obj_set_size(content, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_set_style_min_width(content, lv_pct(100), LV_PART_MAIN);
    lv_obj_set_style_min_height(content, lv_pct(100), LV_PART_MAIN);
    lv_obj_set_clickable(content, false);
    return page;
}

lv_obj_t *UIFlow_PageContent(lv_obj_t *page)
{
    return lv_obj_get_child(page, 0);
}

void UIFlow_SetRollerRows(lv_obj_t *roller, unsigned rows)
{
    if (!rows) return;
    int32_t height = lv_obj_get_style_height(roller, LV_PART_MAIN);
    height -= 2 * lv_obj_get_style_border_width(roller, LV_PART_MAIN);
    int32_t line = lv_font_get_line_height(lv_obj_get_style_text_font(roller, LV_PART_MAIN));
    int32_t gap = LV_MAX(0, (height + (int32_t)rows / 2) / (int32_t)rows - line);
    lv_obj_set_style_text_line_space(roller, gap, LV_PART_MAIN);
    lv_obj_set_style_text_line_space(roller, gap, LV_PART_SELECTED);
}
