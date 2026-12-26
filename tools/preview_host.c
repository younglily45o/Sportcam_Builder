/* Host display and touch driver for Rust-exported Novatek LVGL 7 screens. */
#define _POSIX_C_SOURCE 200809L
#include "builder_ui.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef PREVIEW_X11
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/keysym.h>
#include <time.h>
#endif

#ifdef PREVIEW_INDEX_PALETTE
#include "preview_palette.h"
#endif

/* Some LVGL 7 SDK roller implementations call the platform sound service. */
void gxsound_play_again(void) {}
void gxsound_continue_play_mode(bool enabled) { (void)enabled; }
void UISound_PlayContinueStart(int index) { (void)index; }

static uint8_t *rgba;
static unsigned long flush_count;
static lv_indev_t *pointer;
static lv_point_t point;
static lv_indev_state_t pointer_state = LV_INDEV_STATE_REL;

static bool read_pointer(lv_indev_drv_t *driver, lv_indev_data_t *data)
{
    (void)driver;
    data->point = point;
    data->state = pointer_state;
    return false;
}

static void update_pointer(int x, int y, lv_indev_state_t state)
{
    point.x = x;
    point.y = y;
    pointer_state = state;
    lv_task_ready(pointer->driver.read_task);
    lv_task_handler();
}

static void advance(uint32_t duration)
{
    while (duration > 0) {
        uint32_t step = duration > 16 ? 16 : duration;
        lv_tick_inc(step);
        lv_task_handler();
        duration -= step;
    }
}

static void flush(lv_disp_drv_t *driver, const lv_area_t *area, lv_color_t *pixels)
{
    for (lv_coord_t y = area->y1; y <= area->y2; ++y) {
        for (lv_coord_t x = area->x1; x <= area->x2; ++x) {
            lv_color_t pixel = *pixels++;
            if (x < 0 || x >= LV_HOR_RES_MAX || y < 0 || y >= LV_VER_RES_MAX) continue;
            uint8_t *dst = rgba + 4 * ((size_t)y * LV_HOR_RES_MAX + x);
#ifdef PREVIEW_INDEX_PALETTE
            memcpy(dst, preview_palette[pixel.full], 4);
#else
            lv_color32_t value;
            value.full = lv_color_to32(pixel);
            dst[0] = LV_COLOR_GET_R32(value);
            dst[1] = LV_COLOR_GET_G32(value);
            dst[2] = LV_COLOR_GET_B32(value);
#if LV_COLOR_SCREEN_TRANSP
            dst[3] = LV_COLOR_GET_A32(value);
#else
            dst[3] = 255;
#endif
#endif
        }
    }
    ++flush_count;
    lv_disp_flush_ready(driver);
}

#ifdef PREVIEW_X11
static unsigned long pack_channel(unsigned value, unsigned long mask)
{
    if (!mask) return 0;
    unsigned shift = 0;
    while (((mask >> shift) & 1ul) == 0) ++shift;
    return (((value * (mask >> shift) + 127) / 255) << shift) & mask;
}

static void redraw(Display *x, Window window, XImage *img, GC gc)
{
    for (int y = 0; y < LV_VER_RES_MAX; ++y) {
        for (int col = 0; col < LV_HOR_RES_MAX; ++col) {
            const uint8_t *src = rgba + 4 * ((size_t)y * LV_HOR_RES_MAX + col);
            unsigned a = src[3];
            unsigned long pixel = pack_channel((src[0]*a+127)/255, img->red_mask)
                                | pack_channel((src[1]*a+127)/255, img->green_mask)
                                | pack_channel((src[2]*a+127)/255, img->blue_mask);
            XPutPixel(img, col, y, pixel);
        }
    }
    XPutImage(x, window, gc, img, 0, 0, 0, 0, LV_HOR_RES_MAX, LV_VER_RES_MAX);
    XFlush(x);
}

static uint64_t millis(void)
{
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (uint64_t)now.tv_sec * 1000 + (uint64_t)now.tv_nsec / 1000000;
}

static int run_window(const char *screen)
{
    Display *x = XOpenDisplay(NULL);
    if (!x) {
        fprintf(stderr, "Cannot open the X11 display\n");
        return 1;
    }
    int n = DefaultScreen(x);
    Window window = XCreateSimpleWindow(x, RootWindow(x,n), 0, 0, LV_HOR_RES_MAX, LV_VER_RES_MAX,
                                       0, BlackPixel(x,n), BlackPixel(x,n));
    XSizeHints hints = {0};
    hints.flags = PMinSize | PMaxSize;
    hints.min_width = hints.max_width = LV_HOR_RES_MAX;
    hints.min_height = hints.max_height = LV_VER_RES_MAX;
    XSetWMNormalHints(x, window, &hints);
    XStoreName(x, window, screen);
    XSelectInput(x, window, ExposureMask | PointerMotionMask | ButtonPressMask | ButtonReleaseMask |
                 KeyPressMask | FocusChangeMask);
    Atom close_event = XInternAtom(x, "WM_DELETE_WINDOW", False);
    XSetWMProtocols(x, window, &close_event, 1);
    XImage *img = XCreateImage(x, DefaultVisual(x,n), DefaultDepth(x,n), ZPixmap, 0, NULL,
                               LV_HOR_RES_MAX, LV_VER_RES_MAX, 32, 0);
    if (!img || !(img->data = calloc((size_t)img->bytes_per_line, img->height))) {
        if (img) XDestroyImage(img);
        XCloseDisplay(x);
        return 1;
    }
    XMapRaised(x, window);
    GC gc = XCreateGC(x, window, 0, NULL);
    uint64_t last = millis();
    unsigned long shown = 0;
    int running = 1;
    while (running) {
        while (XPending(x)) {
            XEvent e;
            XNextEvent(x, &e);
            if ((e.type == ClientMessage && (Atom)e.xclient.data.l[0] == close_event) ||
                (e.type == KeyPress && XLookupKeysym(&e.xkey, 0) == XK_Escape)) {
                running = 0;
            } else if ((e.type == ButtonPress || e.type == ButtonRelease) && e.xbutton.button == Button1) {
                update_pointer(e.xbutton.x, e.xbutton.y, e.type == ButtonPress ? LV_INDEV_STATE_PR : LV_INDEV_STATE_REL);
            } else if (e.type == MotionNotify) {
                update_pointer(e.xmotion.x, e.xmotion.y, pointer_state);
            } else if (e.type == FocusOut && pointer_state == LV_INDEV_STATE_PR) {
                update_pointer(point.x, point.y, LV_INDEV_STATE_REL);
            } else if (e.type == Expose) {
                shown = 0;
            }
        }
        uint64_t now = millis();
        advance((uint32_t)(now-last));
        last = now;
        if (shown != flush_count) {
            redraw(x, window, img, gc);
            shown = flush_count;
        }
        struct timespec wait = {0, 8 * 1000000};
        nanosleep(&wait, NULL);
    }
    XFreeGC(x, gc);
    XDestroyImage(img);
    XDestroyWindow(x, window);
    XCloseDisplay(x);
    return 0;
}
#endif

#ifdef PREVIEW_MATCH_MONTSERRAT16
#if !LV_FONT_MONTSERRAT_16
#error The comparison fallback requires LV_FONT_MONTSERRAT_16 in the SDK configuration
#endif
static const lv_font_t *comparison_font(const char *name)
{
    if (!name || !*name || strncmp(name, "montserrat ", 11) == 0) return NULL;
    return &lv_font_montserrat_16;
}
#endif

int main(int argc, char **argv)
{
    if (argc < 5 || ((argc-5) % 2) != 0) return 2;
    const size_t frame_size = (size_t)LV_HOR_RES_MAX * LV_VER_RES_MAX;
    rgba = calloc(frame_size, 4);
    unsigned lines = LV_VER_RES_MAX < 32 ? LV_VER_RES_MAX : 32;
    unsigned count = LV_HOR_RES_MAX * lines;
    lv_color_t *draw_pixels = calloc(count, sizeof(*draw_pixels));
    if (!rgba || !draw_pixels) return 1;

    lv_init();
    lv_disp_buf_t draw_buffer;
    lv_disp_buf_init(&draw_buffer, draw_pixels, NULL, count);
    lv_disp_drv_t driver;
    lv_disp_drv_init(&driver);
    driver.hor_res = LV_HOR_RES_MAX;
    driver.ver_res = LV_VER_RES_MAX;
    driver.buffer = &draw_buffer;
    driver.flush_cb = flush;
#if LV_COLOR_SCREEN_TRANSP
    driver.screen_transp = 1;
#endif
    lv_disp_t *display = lv_disp_drv_register(&driver);
    if (!display) return 1;
#if LV_COLOR_SCREEN_TRANSP
    lv_disp_set_bg_opa(display, LV_OPA_TRANSP);
#endif
    lv_indev_drv_t input;
    lv_indev_drv_init(&input);
    input.type = LV_INDEV_TYPE_POINTER;
    input.read_cb = read_pointer;
    input.disp = display;
    pointer = lv_indev_drv_register(&input);
    if (!pointer) return 1;

    const builder_hooks_t *hooks = NULL;
#ifdef PREVIEW_MATCH_MONTSERRAT16
    /* Only the compare command can enable this controlled resource substitution. */
    const builder_hooks_t fallback = {.font = comparison_font};
    hooks = &fallback;
#endif
    lv_obj_t *root = builder_screen_create(argv[1], argv[2][0] ? argv[2] : NULL, hooks);
    if (!root) {
        fprintf(stderr, "Cannot create LVGL screen %s\n", argv[1]);
        return 1;
    }
    lv_scr_load(root);
    lv_refr_now(display);
    for (int i = 5; i < argc; i += 2) {
        int x = atoi(argv[i]), y = atoi(argv[i+1]);
        update_pointer(x, y, LV_INDEV_STATE_PR);
        advance(64);
        update_pointer(x, y, LV_INDEV_STATE_REL);
        advance(32);
    }
    advance((uint32_t)strtoul(argv[4], NULL, 10));
    lv_refr_now(display);
#ifdef PREVIEW_X11
    if (run_window(argv[1])) return 1;
    lv_refr_now(display);
#endif
    if (!flush_count) {fprintf(stderr, "LVGL did not flush the display\n"); return 1;}
    FILE *out = fopen(argv[3], "wb");
    if (!out) {perror(argv[3]); return 1;}
    int ok = fwrite(rgba, 4, frame_size, out) == frame_size;
    if (fclose(out) != 0) ok = 0;
    fprintf(stderr, "%s: %lu native LVGL display flushes\n", argv[1], flush_count);
    free(rgba);
    free(draw_pixels);
    return ok ? 0 : 1;
}
