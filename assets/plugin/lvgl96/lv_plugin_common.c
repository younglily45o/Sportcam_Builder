
#include <string.h>
#include "Resource/Plugin/lv_plugin_common.h"

typedef struct {
    lv_plugin_res_id string_id;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type;
} lv_plugin_label_ext_t;

typedef struct {
    lv_plugin_res_id string_id;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type_bg;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type_btn;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type_btn_bg;
} lv_plugin_msgbox_ext_t;

typedef struct {

	lv_plugin_res_id		curr_language_id;
	lv_obj_t*				root_scr;
	lv_obj_t*				tmp_scr;

} lv_plugin_internal_t;


static void *get_metadata(lv_obj_t *obj);

static lv_plugin_res_t* g_res = NULL;
static lv_plugin_internal_t g_internal_param;

bool lv_plugin_point_on_obj(lv_obj_t *obj, const lv_point_t *point)
{
    lv_area_t bounds;
    lv_obj_get_click_area(obj, &bounds);
    return point->x >= bounds.x1 && point->x <= bounds.x2 &&
           point->y >= bounds.y1 && point->y <= bounds.y2;
}

static lv_obj_t *lv_plugin_click_effect_get_obj(lv_obj_t **obj_list[], uint16_t obj_num, int index)
{
	if (obj_list == NULL || index < 0 || index >= (int)obj_num) {
		return NULL;
	}

	if (obj_list[index] == NULL) {
		return NULL;
	}

	return *(obj_list[index]);
}

static void lv_plugin_click_effect_apply(lv_plugin_click_effect_t *effect, lv_obj_t *obj, uint8_t pressed)
{
	if (effect == NULL || obj == NULL) {
		return;
	}

	if (effect->bg_enable) {
		lv_obj_set_style_bg_color(obj,
			pressed ? effect->pressed_bg_color : effect->normal_bg_color, effect->part);
	}

	if (effect->transform_enable) {
		int32_t value = pressed ? effect->pressed_transform : 0;
		lv_obj_set_style_transform_width(obj, value, effect->part);
		lv_obj_set_style_transform_height(obj, value, effect->part);
	}
}

void lv_plugin_click_effect_clear(lv_plugin_click_effect_t *effect, lv_obj_t **obj_list[], uint16_t obj_num)
{
	lv_obj_t *obj;

	if (effect == NULL || effect->pressed_index < 0) {
		return;
	}

	obj = lv_plugin_click_effect_get_obj(obj_list, obj_num, effect->pressed_index);
	lv_plugin_click_effect_apply(effect, obj, 0);
	effect->pressed_index = -1;
}

int lv_plugin_click_effect_press(lv_plugin_click_effect_t *effect, lv_obj_t **obj_list[], uint16_t obj_num, const lv_point_t *point)
{
	lv_indev_t *indev;
	lv_point_t last_point;
	uint16_t i;

	if (effect == NULL || obj_list == NULL) {
		return -1;
	}

	lv_plugin_click_effect_clear(effect, obj_list, obj_num);

	if (point != NULL) {
		last_point = *point;
	} else {
		indev = lv_indev_active();
		if (indev == NULL) {
			return -1;
		}
		lv_indev_get_point(indev, &last_point);
	}

	for (i = 0; i < obj_num; i++) {
		lv_obj_t *obj = lv_plugin_click_effect_get_obj(obj_list, obj_num, i);
		if (obj != NULL && !lv_obj_is_hidden(obj) && lv_plugin_point_on_obj(obj, &last_point)) {
			effect->pressed_index = i;
			lv_plugin_click_effect_apply(effect, obj, 1);
			return i;
		}
	}

	return -1;
}

void lv_plugin_click_effect_set_transform(lv_plugin_click_effect_t *effect, int32_t pressed_transform)
{
	if (effect == NULL) {
		return;
	}

	effect->pressed_transform = pressed_transform;
	effect->transform_enable = pressed_transform != 0;
}

void lv_plugin_init(void)
{
	static uint8_t is_init = 0;

	if(!is_init){

		is_init = 1;
        /* Screen callbacks use these IDs in switch statements. Register them in
         * order at startup so later LVGL clients get distinct IDs. */
        for(uint32_t id = LV_PLUGIN_EVENT_FIRST; id < _LV_PLUGIN_EVENT_LAST; ++id) {
            uint32_t registered = lv_event_register_id();
            LV_ASSERT(registered == id);
            LV_UNUSED(registered);
        }
		memset(&g_internal_param, 0, sizeof(lv_plugin_internal_t));


		g_internal_param.root_scr = lv_obj_create(NULL);
		g_internal_param.tmp_scr = lv_obj_create(NULL);
		g_internal_param.curr_language_id = LV_PLUGIN_RES_ID_NONE;

        lv_obj_set_style_bg_opa(g_internal_param.root_scr, LV_OPA_TRANSP, LV_PART_MAIN);
        lv_obj_set_scrollable(g_internal_param.root_scr, false);
        lv_obj_set_scrollable(g_internal_param.tmp_scr, false);
        lv_screen_load(g_internal_param.root_scr);
	}
}

LV_PLUG_RET lv_plugin_install_resource(lv_plugin_res_t* res)
{
	LV_ASSERT_NULL(res);
	if(0 == res->font_table_size ||
	   0 == res->img_table_size ||
	   0 == res->language_table_size ||
	   0 == res->string_table_size ||
	   NULL == res->language_font_map ||
	   NULL == res->language_table ||
	   NULL == res->fixed_language_string_id_table ||
	   NULL == res->font_table ||
	   NULL == res->img_table
	)
		return LV_PLUG_ERR_INVALID_RES;

	g_res = res;
    if (!g_internal_param.curr_language_id || g_internal_param.curr_language_id >= res->language_table_size)
        g_internal_param.curr_language_id = res->language_table_size > 1 ? 1 : LV_PLUGIN_RES_ID_NONE;

	return LV_PLUG_SUCCESS;
}

/* Page factories can also be called directly after display initialization. */
LV_PLUG_RET lv_plugin_prepare_resource(lv_plugin_res_t *res)
{
    lv_plugin_init();
    return g_res == res ? LV_PLUG_SUCCESS : lv_plugin_install_resource(res);
}

const lv_plugin_img_t* lv_plugin_get_img(lv_plugin_res_id id)
{
	const lv_plugin_res_t* res = g_res;

	LV_ASSERT_NULL(res);
	const uint16_t size = g_res->img_table_size;

	if(id >= size)
	{
		LV_LOG_ERROR("resource id[%u] is out of range(%u)", id, size);
		return NULL;
	}

	return &res->img_table[id];
}

LV_PLUG_RET	lv_plugin_msgbox_update_font(lv_obj_t* msgbox, int32_t part)
{

	LV_CHECK_OBJ(msgbox, &lv_msgbox_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_msgbox_is_ext_attr_allocated(msgbox)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}

	lv_plugin_msgbox_ext_t* ext = get_metadata(msgbox);
    lv_plugin_res_id string_id = ext->string_id;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type;

    switch(part)
    {
    default:
    case LV_PART_MAIN:
        font_type = ext->font_type_bg;
        break;

    case LV_PART_SELECTED:
        font_type = ext->font_type_btn;
        break;

    case LV_PART_ITEMS:
        font_type = ext->font_type_btn_bg;
        break;
    }

    lv_obj_t *target = part == LV_PART_MAIN ? msgbox : lv_msgbox_get_footer(msgbox);
    if(!target) return LV_PLUG_SUCCESS;
    if(part == LV_PART_SELECTED) {
        for(uint32_t i = 0; i < lv_obj_get_child_count(target); ++i)
            lv_plugin_obj_update_font_ex(lv_obj_get_child(target, i), string_id, LV_PART_MAIN, font_type);
        return LV_PLUG_SUCCESS;
    }
    return lv_plugin_obj_update_font_ex(target, string_id, LV_PART_MAIN, font_type);
}

LV_PLUG_RET	lv_plugin_label_update_font(lv_obj_t* label, int32_t part)
{
	LV_CHECK_OBJ(label, &lv_label_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_label_is_ext_attr_allocated(label)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}

    lv_plugin_label_ext_t* ext = get_metadata(label);
    lv_plugin_res_id string_id = ext->string_id;
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type = ext->font_type;

    return lv_plugin_obj_update_font_ex(label, string_id, part, font_type);
}

LV_PLUG_RET	lv_plugin_obj_update_font_ex(lv_obj_t* obj, lv_plugin_res_id string_id, int32_t part, LV_PLUGIN_LANGUAGE_FONT_TYPE font_type)
{
    const lv_plugin_res_t* res = g_res;
    const lv_plugin_internal_t* inter_param = &g_internal_param;
    lv_plugin_res_id font_id = LV_PLUGIN_RES_ID_NONE;
    if (!res || !res->language_font_type_size || !inter_param->curr_language_id)
        return LV_PLUG_SUCCESS;
    lv_plugin_res_id* curr_lang_fonts = res->language_font_map[inter_param->curr_language_id];
    lv_plugin_res_id*  fonts = NULL;

    LV_ASSERT_NULL(res);
    if(string_id != LV_PLUGIN_RES_ID_NONE){

        if(string_id < res->string_table_size){

            lv_plugin_res_id language_id = res->fixed_language_string_id_table[string_id];

            if(language_id != LV_PLUGIN_RES_ID_NONE)
                fonts = res->language_font_map[language_id];
            else
                fonts = curr_lang_fonts;
        }
        /* don't care string id, just update font according to current language */
        else{
            fonts = curr_lang_fonts;
        }

        if((font_type >= res->language_font_type_size) || (font_type == LV_PLUGIN_LANGUAGE_FONT_TYPE_NUM)){
            font_type = LV_PLUGIN_LANGUAGE_FONT_TYPE_0;

            LV_LOG_WARN("font type %u exceeds resource table size %u", font_type, res->language_font_type_size);
        }

        font_id = fonts[font_type];
    }
    else{
        return LV_PLUG_SUCCESS;
    }

    LV_LOG_TRACE("update string id(%u) with font%u(%u)", string_id, font_type, font_id);

    return lv_plugin_obj_set_font(obj, font_id, part);
}

LV_PLUG_RET	lv_plugin_obj_update_font(lv_obj_t* obj, lv_plugin_res_id string_id, int32_t part)
{
    return lv_plugin_obj_update_font_ex(obj, string_id, part, LV_PLUGIN_LANGUAGE_FONT_TYPE_0);
}

LV_PLUG_RET lv_plugin_obj_set_font(lv_obj_t* obj, lv_plugin_res_id font_id, int32_t part)
{
	const lv_plugin_font_t* font = lv_plugin_get_font(font_id);

	if(part < 0)
		part = LV_PART_MAIN;

    if(!font || !font->font) return LV_PLUG_ERR_INVALID_RES_ID;
    lv_obj_set_style_text_font(obj, font->font, part);

	return LV_PLUG_SUCCESS;
}

const lv_plugin_font_t* lv_plugin_get_font(lv_plugin_res_id id)
{
	const lv_plugin_res_t* res = g_res;

	LV_ASSERT_NULL(res);
	const uint16_t size = g_res->font_table_size;

	if(id >= size)
	{
		LV_LOG_ERROR("resource id[%u] is out of range(%u)", id, size);
		return NULL;
	}

	return &res->font_table[id];
}

static lv_plugin_string_lookup_cb_t string_lookup;

void lv_plugin_set_string_lookup(lv_plugin_string_lookup_cb_t lookup)
{
    string_lookup = lookup;
}

const lv_plugin_string_t* lv_plugin_get_string(lv_plugin_res_id string_id)
{
	const lv_plugin_res_t* res = g_res;

	LV_ASSERT_NULL(res);
	const lv_plugin_internal_t* inter_param = &g_internal_param;
	const uint16_t size = g_res->string_table_size;
	lv_plugin_string_t* ret = NULL;

	if(string_id >= size)
	{
        if (string_lookup) return string_lookup(string_id);
        LV_LOG_ERROR("resource id[%u] is out of range(%u)", string_id, size);
	}
	else{

		lv_plugin_res_id language_id = res->fixed_language_string_id_table[string_id];

		if(language_id != LV_PLUGIN_RES_ID_NONE){
			ret = &res->language_table[language_id][string_id];
		}
		else if(inter_param->curr_language_id == LV_PLUGIN_RES_ID_NONE){
			ret = NULL;
		}
		else{
			ret = &res->language_table[inter_param->curr_language_id][string_id];
		}
	}

	return ret;
}

void lv_plugin_obj_iterator(lv_obj_t* parent, lv_plugin_iterator_callback cb, bool recursive)
{
    for(int32_t i = (int32_t)lv_obj_get_child_count(parent) - 1; i >= 0; --i) {
        lv_obj_t *child = lv_obj_get_child(parent, i);
        if(recursive) lv_plugin_obj_iterator(child, cb, true);
        if(cb) cb(child);
    }
}

static void _lv_plugin_obj_update_string_callback(lv_obj_t *obj)
{
    if(lv_obj_check_type(obj, &lv_label_class) && lv_plugin_label_is_ext_attr_allocated(obj)) {
        lv_plugin_label_update_font(obj, LV_PART_MAIN);
        lv_plugin_label_update_text(obj);
    }
    else if(lv_obj_check_type(obj, &lv_msgbox_class) && lv_plugin_msgbox_is_ext_attr_allocated(obj)) {
        lv_plugin_msgbox_update_font(obj, LV_PART_MAIN);
        lv_plugin_msgbox_update_font(obj, LV_PART_ITEMS);
        lv_plugin_msgbox_update_font(obj, LV_PART_SELECTED);
        lv_plugin_msgbox_update_text(obj);
    }
}

LV_PLUG_RET lv_plugin_set_active_language(lv_plugin_res_id language_id)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;

	const uint16_t size = g_res->language_table_size;

	if(language_id >= size || language_id == LV_PLUGIN_RES_ID_NONE)
	{
		LV_LOG_ERROR("resource id[%u] is out of range(%u)", language_id, size);
		return LV_PLUG_ERR_INVALID_RES_ID;
	}

	inter_param->curr_language_id = language_id;

    lv_obj_t* child = lv_obj_get_child(inter_param->root_scr, -1);

    if(child){
        lv_plugin_obj_iterator(child, _lv_plugin_obj_update_string_callback, true);
    }

	return LV_PLUG_SUCCESS;
}

lv_plugin_res_id lv_plugin_get_active_language(void)
{
    lv_plugin_internal_t* inter_param = &g_internal_param;
    return inter_param->curr_language_id ;
}

/* Keep resource metadata on its own delete handler. The application can
 * independently use the widget's user_data. */
static void free_metadata(lv_event_t *event)
{
    if(lv_event_get_target(event) == lv_event_get_current_target(event))
        lv_free(lv_event_get_user_data(event));
}

static void *get_metadata(lv_obj_t *obj)
{
    for(uint32_t i = 0; i < lv_obj_get_event_count(obj); ++i) {
        lv_event_dsc_t *handler = lv_obj_get_event_dsc(obj, i);
        if(lv_event_dsc_get_cb(handler) == free_metadata)
            return lv_event_dsc_get_user_data(handler);
    }
    return NULL;
}

static void *allocate_metadata(lv_obj_t *obj, size_t size)
{
    void *data = get_metadata(obj);
    if(!data) {
        data = lv_malloc_zeroed(size);
        if(data && !lv_obj_add_event_cb(obj, free_metadata, LV_EVENT_DELETE, data)) {
            lv_free(data);
            return NULL;
        }
    }
    return data;
}

bool lv_plugin_label_is_ext_attr_allocated(lv_obj_t *obj)
{
    return get_metadata(obj) != NULL;
}

bool lv_plugin_msgbox_is_ext_attr_allocated(lv_obj_t *obj)
{
    return get_metadata(obj) != NULL;
}

void *lv_plugin_label_allocate_ext_attr(lv_obj_t *label)
{
    LV_CHECK_OBJ(label, &lv_label_class, return NULL);
    return allocate_metadata(label, sizeof(lv_plugin_label_ext_t));
}

void *lv_plugin_msgbox_allocate_ext_attr(lv_obj_t *msgbox)
{
    LV_CHECK_OBJ(msgbox, &lv_msgbox_class, return NULL);
    return allocate_metadata(msgbox, sizeof(lv_plugin_msgbox_ext_t));
}

LV_PLUG_RET	lv_plugin_label_update_text(lv_obj_t* label)
{
	LV_CHECK_OBJ(label, &lv_label_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_label_is_ext_attr_allocated(label)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}

	lv_plugin_label_ext_t* ext = get_metadata(label);
    const lv_plugin_res_t* res = g_res;

    if((ext->string_id != LV_PLUGIN_RES_ID_NONE) && (ext->string_id < res->string_table_size)){
        return lv_plugin_label_set_text(label, ext->string_id);
    }
    else{
        return LV_PLUG_SUCCESS;
    }
}

LV_PLUG_RET	lv_plugin_msgbox_update_text(lv_obj_t* msgbox)
{
	LV_CHECK_OBJ(msgbox, &lv_msgbox_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_msgbox_is_ext_attr_allocated(msgbox)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}

	lv_plugin_msgbox_ext_t* ext = get_metadata(msgbox);
    const lv_plugin_res_t* res = g_res;

    if((ext->string_id != LV_PLUGIN_RES_ID_NONE) && (ext->string_id < res->string_table_size)){
        return lv_plugin_msgbox_set_text(msgbox, ext->string_id);
    }
    else{
        return LV_PLUG_SUCCESS;
    }
}

LV_PLUG_RET	lv_plugin_img_set_src(lv_obj_t* img,  lv_plugin_res_id img_id)
{
	LV_CHECK_OBJ(img, &lv_image_class, return LV_PLUG_ERR_INVALID_OBJ);

	const lv_plugin_img_t* src = lv_plugin_get_img(img_id);

	if(NULL == src){
		LV_LOG_ERROR("invalid img id[%u]!", img_id);
		return LV_PLUG_ERR_INVALID_RES_ID;
	}

	if(src->img != NULL){
		lv_image_set_src(img, src->img);
	}
	else{
		LV_LOG_ERROR("NULL source of img id[%u]!, ignore setting", img_id);
		return LV_PLUG_ERR_INVALID_RES;
	}

	return LV_PLUG_SUCCESS;
}

LV_PLUG_RET	lv_plugin_label_set_font_type(lv_obj_t* label,  LV_PLUGIN_LANGUAGE_FONT_TYPE font_type)
{
    LV_CHECK_OBJ(label, &lv_label_class, return LV_PLUG_ERR_INVALID_OBJ);

    if(!lv_plugin_label_is_ext_attr_allocated(label)){
        return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
    }

    if(font_type == LV_PLUGIN_LANGUAGE_FONT_TYPE_NUM){
        LV_LOG_ERROR("font_type(%u) is out of range!", font_type);
        return LV_PLUG_ERR_INVALID_RES_ID;
    }

    lv_plugin_label_ext_t* ext = get_metadata(label);

    ext->font_type = font_type;

    return LV_PLUG_SUCCESS;
}

LV_PLUG_RET	lv_plugin_msgbox_set_font_type(lv_obj_t* msgbox,  LV_PLUGIN_LANGUAGE_FONT_TYPE font_type, lv_part_t part)
{
    LV_CHECK_OBJ(msgbox, &lv_msgbox_class, return LV_PLUG_ERR_INVALID_OBJ);

    if(!lv_plugin_msgbox_is_ext_attr_allocated(msgbox)){
        return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
    }

    if(font_type == LV_PLUGIN_LANGUAGE_FONT_TYPE_NUM){
        LV_LOG_ERROR("font_type(%u) is out of range!", font_type);
        return LV_PLUG_ERR_INVALID_RES_ID;
    }

    lv_plugin_msgbox_ext_t* ext = get_metadata(msgbox);

    switch(part)
    {
    default:
    case LV_PART_MAIN:
        ext->font_type_bg = font_type;
        break;

    case LV_PART_SELECTED:
        ext->font_type_btn = font_type;
        break;

    case LV_PART_ITEMS:
        ext->font_type_btn_bg = font_type;
        break;
    }

    return LV_PLUG_SUCCESS;
}

LV_PLUG_RET	lv_plugin_label_set_text(lv_obj_t* label,  lv_plugin_res_id string_id)
{
	LV_CHECK_OBJ(label, &lv_label_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_label_is_ext_attr_allocated(label)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}


	lv_plugin_label_ext_t* ext = get_metadata(label);

    if(LV_PLUGIN_RES_ID_NONE == string_id){

	}
	else{

		const lv_plugin_string_t* string = lv_plugin_get_string(string_id);

		if(string){
            lv_label_set_text(label, string->ptr); /* use lv_label_set_text for arabic */
		}
		else{

			return LV_PLUG_ERR_INVALID_RES_ID;
		}
	}

	ext->string_id = string_id;

	return LV_PLUG_SUCCESS;
}

LV_PLUG_RET	lv_plugin_msgbox_set_text(lv_obj_t* msgbox,  lv_plugin_res_id string_id)
{
	LV_CHECK_OBJ(msgbox, &lv_msgbox_class, return LV_PLUG_ERR_INVALID_OBJ);

	if(!lv_plugin_msgbox_is_ext_attr_allocated(msgbox)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}


	lv_plugin_msgbox_ext_t* ext = get_metadata(msgbox);

	if(LV_PLUGIN_RES_ID_NONE == string_id){

	}
	else{

		const lv_plugin_string_t* string = lv_plugin_get_string(string_id);

		if(string){

			lv_obj_t *content = lv_msgbox_get_content(msgbox);
            lv_obj_t *text = lv_obj_get_child_by_type(content, 0, &lv_label_class);
            if(text) lv_label_set_text(text, string->ptr);
            else lv_msgbox_add_text(msgbox, string->ptr);
		}
		else{

			return LV_PLUG_ERR_INVALID_RES_ID;
		}
	}

	ext->string_id = string_id;

	return LV_PLUG_SUCCESS;
}

LV_PLUG_RET _lv_plugin_scr_attach(lv_obj_t* scr)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;

	lv_obj_set_parent(scr, inter_param->root_scr);

	return LV_PLUG_SUCCESS;
}

LV_PLUG_RET _lv_plugin_scr_detach(lv_obj_t* scr)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;

	/* Damage the visible area before reparenting to the inactive screen. */
	lv_obj_invalidate(scr);
	lv_obj_set_parent(scr, inter_param->tmp_scr);

	return LV_PLUG_SUCCESS;
}


LV_PLUG_RET lv_plugin_scr_open(lv_obj_t* scr, const void * data)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;
	lv_obj_t* parent = lv_obj_get_parent(scr);


	if(parent != inter_param->root_scr && parent != inter_param->tmp_scr){

		LV_LOG_ERROR("invalid obj!");
		return LV_PLUG_ERR_INVALID_OBJ;
	}

    if(parent == inter_param->root_scr){
        return LV_PLUG_SUCCESS;
    }


	lv_obj_remove_state(scr, LV_STATE_DISABLED);

	LV_PLUG_RET ret = _lv_plugin_scr_attach(scr);

    if(ret == LV_PLUG_SUCCESS){
        if (inter_param->curr_language_id) lv_plugin_set_active_language(inter_param->curr_language_id);
    }

    lv_obj_send_event(scr, LV_PLUGIN_EVENT_SCR_OPEN, (void *)data);

	return ret;
}


/* tell is screen ready to be closed */
bool lv_plugin_scr_is_ready_to_be_closed(lv_obj_t* scr)
{

	lv_state_t state = lv_obj_get_state(scr);

	return (state & LV_STATE_DISABLED)? true : false;
}


LV_PLUG_RET lv_plugin_scr_close(lv_obj_t* scr, const void * data)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;
    if(!scr) return LV_PLUG_SUCCESS;
    lv_obj_t *parent = lv_obj_get_parent(scr);
    if(parent == inter_param->tmp_scr) return LV_PLUG_SUCCESS;
    if(parent != inter_param->root_scr) return LV_PLUG_ERR_INVALID_OBJ;
    if(lv_plugin_scr_is_ready_to_be_closed(scr)) return LV_PLUG_SUCCESS;

    int32_t index = lv_obj_get_index(scr);
    for(int32_t i = lv_obj_get_child_count(parent) - 1; i >= index; --i) {
        lv_obj_add_state(lv_obj_get_child(parent, i), LV_STATE_DISABLED);
    }

    lv_obj_t *child = lv_plugin_scr_act();
    while(child && lv_obj_get_parent(child) == parent && lv_plugin_scr_is_ready_to_be_closed(child)) {
        int32_t child_index = lv_obj_get_index(child);
        lv_obj_t *next = child_index > 0 ? lv_obj_get_child(parent, child_index - 1) : NULL;
        _lv_plugin_scr_detach(child);
        lv_obj_remove_state(child, LV_STATE_DISABLED);
        lv_obj_send_event(child, LV_PLUGIN_EVENT_SCR_CLOSE, (void *)data);
        if(next && lv_obj_is_valid(next) && lv_obj_get_parent(next) == parent) {
            if(child == scr) lv_plugin_set_active_language(inter_param->curr_language_id);
            lv_obj_send_event(next, LV_PLUGIN_EVENT_CHILD_SCR_CLOSE, (void *)data);
        }
        if(child == scr || !next || !lv_obj_is_valid(next)) break;
        child = next;
    }
	return LV_PLUG_SUCCESS;
}

lv_obj_t* lv_plugin_scr_create(void)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;
    lv_obj_t *scr = lv_obj_create(inter_param->tmp_scr);
    lv_obj_remove_style_all(scr);
    lv_obj_set_size(scr, LV_PCT(100), LV_PCT(100));
    lv_obj_set_scrollable(scr, false);
    return scr;
}

lv_obj_t* lv_plugin_find_child_by_type(lv_obj_t *obj, lv_obj_t *start_child, const lv_obj_class_t *type)
{
    int32_t index = start_child ? lv_obj_get_index(start_child) : (int32_t)lv_obj_get_child_count(obj);
    while(index > 0) {
        lv_obj_t *child = lv_obj_get_child(obj, --index);
        if(lv_obj_check_type(child, type)) return child;
    }
    return NULL;
}

lv_indev_t* lv_plugin_find_indev_by_type(lv_indev_type_t type)
{
    lv_indev_t *indev = NULL;

    while(true)
    {
        indev = lv_indev_get_next(indev);

        if (indev == NULL)
            break;

        if(lv_indev_get_type(indev) == type){
            break;
        }
    }

    return indev;
}


bool lv_plugin_obj_is_label(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_label_class);
}

bool lv_plugin_obj_is_img(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_image_class);
}

bool lv_plugin_obj_is_imgbtn(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_imagebutton_class);
}

bool lv_plugin_obj_is_cont(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_obj_class);
}

bool lv_plugin_obj_is_btn(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_button_class);
}

bool lv_plugin_obj_is_msgbox(lv_obj_t *obj)
{
    return lv_obj_check_type(obj, &lv_msgbox_class);
}

lv_obj_t* lv_plugin_scr_act()
{
	lv_plugin_internal_t* inter_param = &g_internal_param;
    lv_obj_t* child = lv_obj_get_child(inter_param->root_scr, -1);

	return child;
}

lv_obj_t* lv_plugin_scr_by_index(uint16_t index)
{
    lv_plugin_internal_t* inter_param = &g_internal_param;
    return index < lv_plugin_scr_count() ? lv_obj_get_child(inter_param->root_scr, index) : NULL;
}

uint16_t lv_plugin_scr_count(void)
{
    lv_plugin_internal_t* inter_param = &g_internal_param;
    return lv_obj_get_child_count(inter_param->root_scr);
}


void lv_plugin_start_anim(lv_obj_t* obj, lv_anim_exec_xcb_t exec_cb, 
	int32_t start, int32_t end, uint32_t time,
	lv_anim_path_cb_t path_cb, lv_anim_completed_cb_t ready_cb)
{

	if(obj == NULL || exec_cb == NULL) {	
		LV_LOG_ERROR("obj or exec_cb must not be null!\r\n");
		return;
	}

	if(time != 0) {
		lv_anim_t a_item;
		lv_anim_init(&a_item);
		lv_anim_set_var(&a_item, obj);
		lv_anim_set_exec_cb(&a_item, exec_cb);
		lv_anim_set_values(&a_item, start, end);
		lv_anim_set_duration(&a_item, time);

		if(path_cb != NULL) {
			lv_anim_set_path_cb(&a_item, path_cb);
		}

		if(ready_cb != NULL) {
			lv_anim_set_completed_cb(&a_item, ready_cb);
		}

		lv_anim_start(&a_item);
	}	
	else {
		exec_cb(obj, end);
		if(ready_cb != NULL) {
			ready_cb(NULL);
		}
	}
} 

LV_PLUG_RET lv_plugin_label_update_font_ignore_stringid(lv_obj_t* label, int32_t part)
{
	LV_CHECK_OBJ(label, &lv_label_class, return LV_PLUG_ERR_INVALID_OBJ);
	
	if(!lv_plugin_label_is_ext_attr_allocated(label)){
		return LV_PLUG_ERR_OBJ_EXT_NOT_ALLOCATED;
	}
	
    lv_plugin_label_ext_t* ext = get_metadata(label);
    LV_PLUGIN_LANGUAGE_FONT_TYPE font_type = ext->font_type;
	const lv_plugin_res_t* res = g_res;
	LV_ASSERT_NULL(res);
    lv_plugin_res_id string_id = res->string_table_size;

    return lv_plugin_obj_update_font_ex(label, string_id, part, font_type);
}

lv_obj_t* lv_plugin_get_prev_scr(void)
{
	lv_plugin_internal_t* inter_param = &g_internal_param;
	lv_obj_t* child;

	if(inter_param->root_scr == NULL)
		return NULL;

	child = lv_obj_get_child(inter_param->root_scr, -1);
	if(child == NULL)
		return NULL;

	return lv_obj_get_child(inter_param->root_scr, -2);
}
