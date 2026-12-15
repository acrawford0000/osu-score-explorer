/* SDL owns the desktop window and input. The same Cairo/Pango renderer draws
 * desktop and display-free probe frames. All resources live on the UI thread. */
#define SDL_MAIN_HANDLED
#include <SDL.h>
#include <pango/pangocairo.h>
#include <math.h>
#include <stdint.h>
#include <string.h>

#define NK_INCLUDE_FIXED_TYPES
#define NK_INCLUDE_STANDARD_VARARGS
#define NK_INCLUDE_DEFAULT_ALLOCATOR
#define NK_INCLUDE_STANDARD_IO
#define NK_INCLUDE_STANDARD_BOOL
#define NK_INPUT_MAX 4096
#define NK_IMPLEMENTATION
#if defined(__GNUC__)
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wunused-function"
#endif
#include "nuklear.h"
#if defined(__GNUC__)
#pragma GCC diagnostic pop
#endif

typedef struct { int x, y, w, h; } Box;
typedef struct { int w, h, x, y, wheel, action, clicked, down, ctrl; } Input;
typedef struct {
    struct nk_user_font font;
    int index, align;
} Typeface;

static struct {
    SDL_Window *window;
    SDL_Renderer *renderer;
    SDL_Texture *texture;
    cairo_surface_t *surface;
    cairo_t *cr;
    PangoLayout *layout;
    PangoFontDescription *fonts[12];
    Typeface labels[12][3], edit;
    struct nk_context ctx;
    struct nk_command_buffer *canvas;
    Input frame;
    int hidden, ready, failed, pixel_w, pixel_h, high_surrogate;
} g;

static struct nk_rect rect(Box b) { return nk_rect(b.x, b.y, b.w, b.h); }
static struct nk_color color(int c) { return nk_rgb(c >> 16, (c >> 8) & 255, c & 255); }
static void ink(struct nk_color c) {
    cairo_set_source_rgba(g.cr, c.r / 255., c.g / 255., c.b / 255., c.a / 255.);
}

/* Measure edit runs for cursor positioning. For labels, defer fitting to
 * Pango so Nuklear doesn't truncate the text before shaping and ellipsizing. */
static float measure(nk_handle handle, float height, const char *s, int n) {
    (void)height;
    if (handle.ptr != &g.edit || n <= 0) return 0;
    pango_layout_set_font_description(g.layout, g.fonts[g.edit.index]);
    pango_layout_set_width(g.layout, -1);
    pango_layout_set_text(g.layout, s, n);
    int width;
    pango_layout_get_size(g.layout, &width, NULL);
    return (float)width / PANGO_SCALE;
}

static void make_fonts(void) {
    const int sizes[] = {10, 11, 12, 13, 14, 15, 16, 19, 24, 32, 16, 20};
    for (int i = 0; i < 12; ++i) {
        PangoFontDescription *font = g.fonts[i] = pango_font_description_new();
        pango_font_description_set_family(font, "Sans");
        pango_font_description_set_absolute_size(font, sizes[i] * PANGO_SCALE);
        if (i >= 4 && i <= 9)
            pango_font_description_set_weight(font, i == 7 ? PANGO_WEIGHT_BOLD : PANGO_WEIGHT_SEMIBOLD);
        for (int j = 0; j < 3; ++j) {
            Typeface *t = &g.labels[i][j];
            t->index = i;
            t->align = j;
            t->font.height = (float)sizes[i];
            t->font.width = measure;
            t->font.userdata.ptr = t;
        }
    }
    g.edit = g.labels[2][0];
    g.edit.font.userdata.ptr = &g.edit;
}

/* The resize probe checks that old backbuffers and borrowed image surfaces
 * have actually been released, including references held by Cairo patterns. */
static unsigned surfaces;
static cairo_user_data_key_t surface_key;
static void released(void *unused) { (void)unused; --surfaces; }
static void track(cairo_surface_t *s) {
    if (cairo_surface_set_user_data(s, &surface_key, &surfaces, released) == CAIRO_STATUS_SUCCESS)
        ++surfaces;
}
unsigned sx_handles(void) { return surfaces; }

static void release_buffer(void) {
    if (g.texture) SDL_DestroyTexture(g.texture);
    if (g.layout) g_object_unref(g.layout);
    if (g.cr) cairo_destroy(g.cr);
    if (g.surface) cairo_surface_destroy(g.surface);
    g.texture = NULL;
    g.layout = NULL;
    g.cr = NULL;
    g.surface = NULL;
}

static int resize(int w, int h) {
    int pw = w, ph = h;
    if (!g.hidden && SDL_GetRendererOutputSize(g.renderer, &pw, &ph) < 0) return 0;
    if (w < 1 || h < 1 || pw < 1 || ph < 1 || pw > 16384 || ph > 16384) return 0;
    if (g.surface && g.frame.w == w && g.frame.h == h && g.pixel_w == pw && g.pixel_h == ph)
        return 1;

    release_buffer();
    if (!g.hidden) {
        g.texture = SDL_CreateTexture(g.renderer, SDL_PIXELFORMAT_ARGB8888,
                                      SDL_TEXTUREACCESS_STREAMING, pw, ph);
        if (!g.texture) return 0;
    }
    g.surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, pw, ph);
    if (cairo_surface_status(g.surface) != CAIRO_STATUS_SUCCESS) return 0;
    track(g.surface);
    /* Keep mouse, layout and IME coordinates in points even on Retina. */
    cairo_surface_set_device_scale(g.surface, (double)pw / w, (double)ph / h);
    g.cr = cairo_create(g.surface);
    if (cairo_status(g.cr) != CAIRO_STATUS_SUCCESS) return 0;
    g.layout = pango_cairo_create_layout(g.cr);
    pango_layout_set_auto_dir(g.layout, FALSE);
    pango_layout_set_single_paragraph_mode(g.layout, TRUE);
    pango_layout_set_ellipsize(g.layout, PANGO_ELLIPSIZE_END);
    g.frame.w = w;
    g.frame.h = h;
    g.pixel_w = pw;
    g.pixel_h = ph;
    return 1;
}

static void rounded(double x, double y, double w, double h, double radius) {
    double r = MIN(radius, MIN(w, h) * .5);
    if (r <= 0) {
        cairo_rectangle(g.cr, x, y, w, h);
        return;
    }
    cairo_new_sub_path(g.cr);
    cairo_arc(g.cr, x + w - r, y + r, r, -G_PI_2, 0);
    cairo_arc(g.cr, x + w - r, y + h - r, r, 0, G_PI_2);
    cairo_arc(g.cr, x + r, y + h - r, r, G_PI_2, G_PI);
    cairo_arc(g.cr, x + r, y + r, r, G_PI, G_PI + G_PI_2);
    cairo_close_path(g.cr);
}

/* The Rust UI uses private-use Segoe MDL2 symbols. Draw the controls as
 * paths so their meaning doesn't depend on Windows fonts being installed. */
static void icon(nk_rune code, double x, double y, double size) {
    cairo_t *c = g.cr;
    cairo_translate(c, x, y);
    cairo_scale(c, size / 16, size / 16);
    cairo_set_line_width(c, 1.5);
    cairo_set_line_cap(c, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(c, CAIRO_LINE_JOIN_ROUND);
    switch (code) {
    case 0xe721: /* search */
        cairo_arc(c, 6.5, 6.5, 5, 0, 2 * G_PI);
        cairo_move_to(c, 10, 10); cairo_line_to(c, 14, 14);
        break;
    case 0xe9d2: /* progression */
        cairo_move_to(c, 1, 12); cairo_line_to(c, 6, 7);
        cairo_line_to(c, 9, 10); cairo_line_to(c, 15, 3);
        cairo_move_to(c, 11, 3); cairo_line_to(c, 15, 3); cairo_line_to(c, 15, 7);
        break;
    case 0xe7c1: /* retry */
        cairo_arc(c, 8, 8, 6, G_PI, 2.75 * G_PI);
        cairo_move_to(c, 2, 4); cairo_line_to(c, 2, 8); cairo_line_to(c, 6, 8);
        break;
    case 0xe902: /* compare */
        cairo_rectangle(c, 1, 5, 5, 9); cairo_rectangle(c, 10, 2, 5, 12);
        break;
    case 0xe713: /* settings */
        cairo_arc(c, 8, 8, 5, 0, 2 * G_PI);
        cairo_new_sub_path(c); cairo_arc(c, 8, 8, 1.8, 0, 2 * G_PI);
        cairo_translate(c, 8, 8);
        for (int i = 0; i < 8; ++i) {
            cairo_move_to(c, 5, 0); cairo_line_to(c, 7, 0); cairo_rotate(c, G_PI / 4);
        }
        break;
    case 0xe734: case 0xe735:
        for (int i = 0; i < 10; ++i) {
            double a = i * G_PI / 5, r = i % 2 ? 3.4 : 7;
            cairo_line_to(c, 8 + sin(a) * r, 8 - cos(a) * r);
        }
        cairo_close_path(c);
        if (code == 0xe735) cairo_fill_preserve(c);
        break;
    case 0xe73e:
        cairo_move_to(c, 2, 8); cairo_line_to(c, 6, 12); cairo_line_to(c, 14, 4);
        break;
    case 0xe8d6: /* music */
        cairo_move_to(c, 5, 12); cairo_line_to(c, 5, 4);
        cairo_line_to(c, 14, 2); cairo_line_to(c, 14, 10);
        cairo_stroke(c);
        cairo_arc(c, 3, 12, 2.5, 0, 2 * G_PI);
        cairo_new_sub_path(c); cairo_arc(c, 12, 10, 2.5, 0, 2 * G_PI);
        cairo_fill(c);
        return;
    case 0xe768:
        cairo_move_to(c, 4, 1); cairo_line_to(c, 15, 8); cairo_line_to(c, 4, 15);
        cairo_fill(c);
        return;
    case 0xe769:
        cairo_rectangle(c, 3, 2, 3, 12); cairo_rectangle(c, 10, 2, 3, 12);
        cairo_fill(c);
        return;
    case 0xe80a:
        for (int i = 0; i < 4; ++i)
            cairo_rectangle(c, 1.5 + (i % 2) * 8, 1.5 + (i / 2) * 8, 5, 5);
        break;
    case 0xe8fd:
        for (int i = 3; i <= 13; i += 5) {
            cairo_move_to(c, 2, i); cairo_line_to(c, 14, i);
        }
        break;
    case 0xe946:
        cairo_arc(c, 8, 8, 6.5, 0, 2 * G_PI);
        cairo_move_to(c, 8, 7); cairo_line_to(c, 8, 11);
        cairo_move_to(c, 8, 4.5); cairo_line_to(c, 8, 4.5);
        break;
    }
    cairo_stroke(c);
}

static void draw_text(const struct nk_command_text *s) {
    const Typeface *t = s->font->userdata.ptr;
    cairo_save(g.cr);
    cairo_rectangle(g.cr, s->x, s->y, s->w, s->h);
    cairo_clip(g.cr);
    if (s->background.a) {
        ink(s->background);
        cairo_paint(g.cr);
    }
    ink(s->foreground);
    if (t->index >= 10) {
        nk_rune code;
        nk_utf_decode(s->string, &code, s->length);
        double size = MIN(t->font.height, MIN(s->w, s->h));
        icon(code, s->x + (s->w - size) * t->align / 2, s->y + (s->h - size) / 2, size);
    } else {
        pango_layout_set_font_description(g.layout, g.fonts[t->index]);
        pango_layout_set_alignment(g.layout, (PangoAlignment)t->align);
        pango_layout_set_width(g.layout, t == &g.edit ? -1 : s->w * PANGO_SCALE);
        pango_layout_set_text(g.layout, s->string, s->length);
        int h;
        pango_layout_get_pixel_size(g.layout, NULL, &h);
        cairo_move_to(g.cr, s->x, s->y + (s->h - h) / 2);
        pango_cairo_show_layout(g.cr, g.layout);
    }
    cairo_restore(g.cr);
}

static void draw_image(const struct nk_command_image *s) {
    if (!s->w || !s->h || !s->img.w || !s->img.h) return;
    /* The Rust frame retains these BGRA bytes through sx_end. Ignore alpha
     * like the GDI blit, and release every Cairo reference before returning. */
    cairo_surface_t *img = cairo_image_surface_create_for_data(
        s->img.handle.ptr, CAIRO_FORMAT_RGB24, s->img.w, s->img.h, 4 * s->img.w);
    if (cairo_surface_status(img) == CAIRO_STATUS_SUCCESS) {
        track(img);
        cairo_save(g.cr);
        rounded(s->x, s->y, s->w, s->h + 9, 8.5);
        cairo_clip(g.cr);
        cairo_translate(g.cr, s->x, s->y);
        cairo_scale(g.cr, (double)s->w / s->img.w, (double)s->h / s->img.h);
        cairo_set_source_surface(g.cr, img, 0, 0);
        cairo_pattern_set_extend(cairo_get_source(g.cr), CAIRO_EXTEND_PAD);
        cairo_rectangle(g.cr, 0, 0, s->img.w, s->img.h);
        cairo_fill(g.cr);
        cairo_restore(g.cr);
    }
    cairo_surface_destroy(img);
}

static void paint(void) {
    const struct nk_command *cmd;
    cairo_reset_clip(g.cr);
    nk_foreach(cmd, &g.ctx) {
        switch (cmd->type) {
        case NK_COMMAND_SCISSOR: {
            const struct nk_command_scissor *s = (const void *)cmd;
            cairo_reset_clip(g.cr);
            cairo_rectangle(g.cr, s->x, s->y, s->w, s->h);
            cairo_clip(g.cr);
            break;
        }
        case NK_COMMAND_RECT_FILLED: {
            const struct nk_command_rect_filled *s = (const void *)cmd;
            ink(s->color);
            rounded(s->x, s->y, s->w, s->h, s->rounding);
            cairo_fill(g.cr);
            break;
        }
        case NK_COMMAND_RECT: {
            const struct nk_command_rect *s = (const void *)cmd;
            ink(s->color);
            cairo_set_line_width(g.cr, s->line_thickness);
            rounded(s->x + .5, s->y + .5, s->w - 1, s->h - 1, s->rounding);
            cairo_stroke(g.cr);
            break;
        }
        case NK_COMMAND_LINE: {
            const struct nk_command_line *s = (const void *)cmd;
            ink(s->color);
            cairo_set_line_width(g.cr, s->line_thickness);
            double offset = s->line_thickness % 2 ? .5 : 0;
            cairo_move_to(g.cr, s->begin.x + offset, s->begin.y + offset);
            cairo_line_to(g.cr, s->end.x + offset, s->end.y + offset);
            cairo_stroke(g.cr);
            break;
        }
        case NK_COMMAND_TEXT: draw_text((const void *)cmd); break;
        case NK_COMMAND_IMAGE: draw_image((const void *)cmd); break;
        default: break;
        }
    }
    cairo_surface_flush(g.surface);
}

int sx_copy(const char *text, int len) {
    if (g.hidden || len <= 0) return 0;
    char *terminated = g_strndup(text, len);
    int ok = SDL_SetClipboardText(terminated) == 0;
    g_free(terminated);
    return ok;
}

static void copy_text(nk_handle data, const char *text, int glyphs) {
    (void)data;
    /* Nuklear passes the selection length in runes, sx_copy takes bytes. */
    if (text && glyphs > 0)
        sx_copy(text, (int)(g_utf8_offset_to_pointer(text, glyphs) - text));
}

static void paste(nk_handle data, struct nk_text_edit *edit) {
    (void)data;
    if (g.hidden) return;
    char *s = SDL_GetClipboardText();
    if (!s) return;
    /* Single-line fields. Never split a multibyte character at the limit. */
    size_t n = strcspn(s, "\r\n");
    if (n > 1023) n = 1023;
    const char *end;
    g_utf8_validate(s, (gssize)n, &end);
    if (end > s) nk_textedit_text(edit, s, (int)(end - s));
    SDL_free(s);
}

int sx_secret(char *target, int cap) {
    if (g.hidden || cap <= 0) return 0;
    char *s = SDL_GetClipboardText();
    if (!s) return 0;
    size_t n = strlen(s);
    if (n < (size_t)cap) memcpy(target, s, n);
    else n = 0;
    SDL_free(s);
    return (int)n;
}

void sx_style(int bg, int text, int border, int accent) {
    struct nk_style_edit *e = &g.ctx.style.edit;
    e->normal = e->hover = e->active = nk_style_item_color(color(bg));
    e->text_normal = e->text_hover = e->text_active = color(text);
    e->selected_normal = e->selected_hover = color(accent);
    e->selected_text_normal = e->selected_text_hover = color(bg);
    e->cursor_normal = e->cursor_hover = color(accent);
    e->border_color = color(border);
}

static int shortcut(SDL_Keymod mods) {
#ifdef __APPLE__
    return (mods & (KMOD_GUI | KMOD_CTRL)) != 0;
#else
    return (mods & KMOD_CTRL) != 0;
#endif
}

static void key_event(SDL_KeyboardEvent key) {
    int down = key.type == SDL_KEYDOWN, ctrl = shortcut(key.keysym.mod);
    /* Preserve the action numbers consumed by the shared Rust UI. */
    if (down) {
        switch (key.keysym.sym) {
        case SDLK_ESCAPE: g.frame.action = 27; break;
        case SDLK_UP: g.frame.action = 38; break;
        case SDLK_DOWN: g.frame.action = 40; break;
        case SDLK_PAGEUP: g.frame.action = 33; break;
        case SDLK_PAGEDOWN: g.frame.action = 34; break;
        case SDLK_HOME: g.frame.action = 36; break;
        case SDLK_END: g.frame.action = 35; break;
        case SDLK_F5: g.frame.action = 116; break;
        case SDLK_RETURN: case SDLK_KP_ENTER: g.frame.action = 13; break;
        case SDLK_f: if (ctrl) g.frame.action = 'F'; break;
        default: break;
        }
    }
    enum nk_keys k;
    switch (key.keysym.sym) {
    case SDLK_LSHIFT: case SDLK_RSHIFT: k = NK_KEY_SHIFT; break;
    case SDLK_BACKSPACE: k = NK_KEY_BACKSPACE; break;
    case SDLK_DELETE: k = NK_KEY_DEL; break;
    case SDLK_LEFT: k = NK_KEY_LEFT; break;
    case SDLK_RIGHT: k = NK_KEY_RIGHT; break;
    case SDLK_HOME: k = NK_KEY_TEXT_LINE_START; break;
    case SDLK_END: k = NK_KEY_TEXT_LINE_END; break;
    case SDLK_a: k = NK_KEY_TEXT_SELECT_ALL; down &= ctrl; break;
    case SDLK_c: k = NK_KEY_COPY; down &= ctrl; break;
    case SDLK_x: k = NK_KEY_CUT; down &= ctrl; break;
    case SDLK_v: k = NK_KEY_PASTE; down &= ctrl; break;
    default: return;
    }
    /* Nuklear treats two releases in the same frame as a press. Skip
     * inactive shortcuts when ordinary letters arrive in one frame. */
    if (down || nk_input_is_key_down(&g.ctx.input, k))
        nk_input_key(&g.ctx, k, down);
}

static void button(int x, int y, int down) {
    nk_input_motion(&g.ctx, x, y);
    nk_input_button(&g.ctx, NK_BUTTON_LEFT, x, y, down);
}

static int events(int timeout) {
    SDL_Event e;
    int available = timeout < 0 ? SDL_WaitEvent(&e) :
                    timeout > 0 ? SDL_WaitEventTimeout(&e, timeout) : SDL_PollEvent(&e);
    if (timeout < 0 && !available) return -1;
    while (available) {
        switch (e.type) {
        case SDL_QUIT: return 0;
        case SDL_WINDOWEVENT:
            if (e.window.event == SDL_WINDOWEVENT_CLOSE) return 0;
            if (e.window.event == SDL_WINDOWEVENT_FOCUS_LOST) {
                memset(g.ctx.input.keyboard.keys, 0, sizeof g.ctx.input.keyboard.keys);
                button(-1, -1, 0);
            }
            if (e.window.event == SDL_WINDOWEVENT_LEAVE && !g.ctx.input.mouse.buttons[NK_BUTTON_LEFT].down)
                nk_input_motion(&g.ctx, -1, -1);
            break;
        case SDL_KEYDOWN: case SDL_KEYUP:
#ifdef __APPLE__
            if (e.type == SDL_KEYDOWN && e.key.keysym.sym == SDLK_q && (e.key.keysym.mod & KMOD_GUI))
                return 0;
#endif
            key_event(e.key);
            break;
        case SDL_TEXTINPUT: {
            const char *s = e.text.text;
            int left = (int)strlen(s);
            while (left > 0) {
                nk_rune code;
                int count = nk_utf_decode(s, &code, left);
                if (!count) break;
                if (code >= 32 && code != 127) nk_input_unicode(&g.ctx, code);
                s += count;
                left -= count;
            }
            break;
        }
        case SDL_MOUSEMOTION:
            nk_input_motion(&g.ctx, e.motion.x, e.motion.y);
            break;
        case SDL_MOUSEBUTTONDOWN: case SDL_MOUSEBUTTONUP:
            if (e.button.button == SDL_BUTTON_LEFT) {
                button(e.button.x, e.button.y, e.type == SDL_MOUSEBUTTONDOWN);
                return 1; /* Keep press and release in separate Nuklear frames. */
            }
            break;
        case SDL_MOUSEWHEEL: {
            double steps = e.wheel.y;
#if SDL_VERSION_ATLEAST(2, 0, 18)
            if (e.wheel.preciseY) steps = e.wheel.preciseY;
#endif
            if (e.wheel.direction == SDL_MOUSEWHEEL_FLIPPED) steps = -steps;
            g.frame.wheel += (int)lround(120 * steps);
            break;
        }
        case SDL_RENDER_DEVICE_RESET: release_buffer(); break;
        case SDL_DROPFILE: case SDL_DROPTEXT: SDL_free(e.drop.file); break;
        default: break;
        }
        available = SDL_PollEvent(&e);
    }
    return 1;
}

void sx_close(void) {
    if (g.ready) nk_free(&g.ctx);
    for (int i = 0; i < 12; ++i)
        if (g.fonts[i]) pango_font_description_free(g.fonts[i]);
    release_buffer();
    if (g.renderer) SDL_DestroyRenderer(g.renderer);
    if (g.window) {
        SDL_StopTextInput();
        SDL_DestroyWindow(g.window);
    }
    if (!g.hidden) SDL_QuitSubSystem(SDL_INIT_VIDEO);
    memset(&g, 0, sizeof g);
}

int sx_open(int hidden) {
    if (g.ready) return 0;
    g.hidden = hidden;
    if (!hidden) {
        SDL_SetMainReady();
        if (SDL_InitSubSystem(SDL_INIT_VIDEO) < 0) goto fail;
        SDL_Rect bounds = {0, 0, 1450, 980};
        SDL_GetDisplayUsableBounds(0, &bounds);
        g.window = SDL_CreateWindow("Score Explorer   ·   Nuklear",
            SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
            CLAMP(bounds.w, 980, 1450), CLAMP(bounds.h - 40, 660, 940),
            SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI);
        if (!g.window) goto fail;
        SDL_SetWindowMinimumSize(g.window, 980, 660);
        g.renderer = SDL_CreateRenderer(g.window, -1, 0);
        if (!g.renderer) goto fail;
        SDL_StartTextInput();
    }
    make_fonts();
    if (!nk_init_default(&g.ctx, &g.edit.font)) goto fail;
    g.ready = 1;
    g.ctx.clip.copy = copy_text;
    g.ctx.clip.paste = paste;
    g.ctx.style.window.padding = nk_vec2(0, 0);
    g.ctx.style.window.spacing = nk_vec2(0, 0);
    g.ctx.style.window.border = 0;
    g.ctx.style.window.fixed_background = nk_style_item_color(color(0x2d394d));
    sx_style(0x252f40, 0xfffaf8, 0x455b76, 0xff829a);
    g.ctx.style.edit.rounding = 6;
    g.ctx.style.edit.padding = nk_vec2(9, 6);
    g.ctx.style.edit.border = 1;
    nk_input_begin(&g.ctx);
    return 1;
fail:
    if (!hidden) fprintf(stderr, "SDL initialization failed: %s\n", SDL_GetError());
    sx_close();
    return 0;
}

int sx_begin(Input *input, int timeout, int width, int height) {
    if (g.failed) return -1;
    if (!g.hidden) {
        do {
            int status = events(timeout);
            if (status <= 0) return status;
            SDL_GetWindowSize(g.window, &width, &height);
            timeout = -1;
        } while (width < 1 || height < 1 || (SDL_GetWindowFlags(g.window) & SDL_WINDOW_MINIMIZED));
        g.frame.ctrl = shortcut(SDL_GetModState());
    }
    if (!resize(width, height)) return -1;
    nk_input_end(&g.ctx);
    struct nk_rect full = nk_rect(0, 0, width, height);
    g.frame.x = (int)g.ctx.input.mouse.pos.x;
    g.frame.y = (int)g.ctx.input.mouse.pos.y;
    g.frame.down = nk_input_is_mouse_down(&g.ctx.input, NK_BUTTON_LEFT);
    g.frame.clicked = nk_input_is_mouse_click_in_rect(&g.ctx.input, NK_BUTTON_LEFT, full);
    *input = g.frame;
    nk_begin(&g.ctx, "Score Explorer", full, NK_WINDOW_NO_SCROLLBAR | NK_WINDOW_BACKGROUND);
    g.canvas = nk_window_get_canvas(&g.ctx);
    nk_layout_space_begin(&g.ctx, NK_STATIC, height, 128);
    return 1;
}

void sx_end(void) {
    nk_layout_space_end(&g.ctx);
    nk_end(&g.ctx);
    paint();
    nk_clear(&g.ctx);
    g.failed = cairo_status(g.cr) != CAIRO_STATUS_SUCCESS;
    if (!g.hidden) {
        if (SDL_UpdateTexture(g.texture, NULL, cairo_image_surface_get_data(g.surface),
                              cairo_image_surface_get_stride(g.surface)) < 0 ||
            SDL_RenderCopy(g.renderer, g.texture, NULL, NULL) < 0)
            g.failed = 1;
        else SDL_RenderPresent(g.renderer);
    }
    /* Prepare here so the probe can inject private input between frames. */
    g.frame.action = g.frame.wheel = 0;
    nk_input_begin(&g.ctx);
}

void sx_rect(Box b, int radius, int fill, int border) {
    if (fill >= 0) nk_fill_rect(g.canvas, rect(b), radius, color(fill));
    if (border >= 0) nk_stroke_rect(g.canvas, rect(b), radius, 1, color(border));
}
void sx_line(Box a, int c, int thickness) {
    nk_stroke_line(g.canvas, a.x, a.y, a.w, a.h, thickness, color(c));
}
void sx_clip(Box b) { nk_push_scissor(g.canvas, rect(b)); }
void sx_text(Box b, int index, int align, int c, const char *s, int n) {
    if (index < 0 || index >= 12 || align < 0 || align > 2 || n <= 0 || b.w <= 0 || b.h <= 0) return;
    nk_draw_text(g.canvas, rect(b), s, n, &g.labels[index][align].font,
                 nk_rgba(0, 0, 0, 0), color(c));
}
void sx_image(Box b, const void *pixels, int w, int h) {
    struct nk_image image = nk_image_ptr((void *)pixels);
    image.w = (unsigned short)w;
    image.h = (unsigned short)h;
    nk_draw_image(g.canvas, rect(b), &image, nk_white);
}
int sx_edit(Box b, char *s, int *len, int capacity, int focus) {
    nk_layout_space_push(&g.ctx, rect(b));
    if (focus) nk_edit_focus(&g.ctx, NK_EDIT_ALWAYS_INSERT_MODE);
    nk_flags flags = NK_EDIT_FIELD | NK_EDIT_CLIPBOARD | NK_EDIT_AUTO_SELECT | NK_EDIT_ALWAYS_INSERT_MODE;
    nk_flags result = nk_edit_string(&g.ctx, flags, s, len, capacity, nk_filter_default);
    if (!(result & NK_EDIT_ACTIVE)) return 0;
    if (!g.hidden) {
        SDL_Rect area = {b.x, b.y, b.w, b.h};
        SDL_SetTextInputRect(&area);
    }
    return 1;
}

void sx_simulate(int kind, int x, int y) {
    if (!g.hidden) return;
    switch (kind) {
    case 0: nk_input_motion(&g.ctx, x, y); break;
    case 1: case 2: button(x, y, kind == 1); break;
    case 3: /* The shared probe sends one UTF-16 code unit at a time. */
        if (x >= 0xd800 && x <= 0xdbff) {
            g.high_surrogate = x;
            return;
        }
        if (x >= 0xdc00 && x <= 0xdfff) {
            if (!g.high_surrogate) return;
            x = 0x10000 + (g.high_surrogate - 0xd800) * 1024 + x - 0xdc00;
        }
        g.high_surrogate = 0;
        if (x >= 32 && x != 127 && x <= 0x10ffff) nk_input_unicode(&g.ctx, x);
        break;
    case 4: g.frame.action = x; break;
    }
}

int sx_snapshot(void *target, size_t bytes) {
    if (!g.hidden || !g.surface || g.failed || bytes != (size_t)g.pixel_w * g.pixel_h * 4) return 0;
    memcpy(target, cairo_image_surface_get_data(g.surface), bytes);
    return 1;
}
