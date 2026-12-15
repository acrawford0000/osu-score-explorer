/* Single UI thread. Nuklear owns the input, edit state, layout and command
 * list. All GDI handles and the one reusable client-size DIB belong here. */
#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#define _WIN32_WINNT 0x0A00
#define _CRT_SECURE_NO_WARNINGS
#include <windows.h>
#include <windowsx.h>
#include <imm.h>
#include <stdint.h>
#include <math.h>
#include <string.h>
#define NK_INPUT_MAX 2048
#define NK_INCLUDE_FIXED_TYPES
#define NK_INCLUDE_STANDARD_VARARGS
#define NK_INCLUDE_DEFAULT_ALLOCATOR
#define NK_INCLUDE_STANDARD_IO
#define NK_INCLUDE_STANDARD_BOOL
#define NK_IMPLEMENTATION
#ifdef _MSC_VER
#pragma warning(push, 0)
#endif
#include "nuklear.h"
#ifdef _MSC_VER
#pragma warning(pop)
#endif

typedef struct { int x,y,w,h; } Box;
typedef struct { int w,h,x,y,wheel,action,clicked,down,ctrl; } Input;
typedef struct { struct nk_user_font font; HFONT handle; int align; } Typeface;
static struct {
    HWND window;
    HDC dc;
    HBITMAP bitmap;
    HGDIOBJ original;
    void *pixels;
    int width,height,hidden,quit,refresh,ready;
    float dpi;
    unsigned high;
    Input frame;
    struct nk_context ctx;
    struct nk_command_buffer *canvas;
    Typeface fonts[12][3];
} g;

static int px(int n) {return (int)lroundf(n*g.dpi);}
static int dip(int n) {return (int)lroundf(n/g.dpi);}
static struct nk_color color(int c) {return nk_rgb(c>>16,(c>>8)&255,c&255);}
static COLORREF rgb(struct nk_color c) {return RGB(c.r,c.g,c.b);}
static struct nk_rect rect(Box b) {return nk_rect((float)b.x,(float)b.y,(float)b.w,(float)b.h);}
static float measure(nk_handle data,float height,const char *s,int n) {
    (void)height;
    WCHAR w[2048]; SIZE size = {0};
    if(n<=0) return 0;
    int len=MultiByteToWideChar(CP_UTF8,0,s,n,w,2048);
    HGDIOBJ old=SelectObject(g.dc,((Typeface*)data.ptr)->handle);
    GetTextExtentPoint32W(g.dc,w,len,&size);
    SelectObject(g.dc,old);
    return size.cx/g.dpi;
}
static void make_fonts(void) {
    const int sizes[]={10,11,12,13,14,15,16,19,24,32,16,20};
    const int weights[]={400,400,400,400,600,600,600,700,600,600,400,400};
    for(int i=0;i<12;i++) for(int j=0;j<3;j++) {
        Typeface *t=&g.fonts[i][j];
        if(t->handle) DeleteObject(t->handle);
        t->handle=CreateFontW(-px(sizes[i]),0,0,0,weights[i],0,0,0,DEFAULT_CHARSET,
             OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,CLEARTYPE_QUALITY,DEFAULT_PITCH,
             i>=10?L"Segoe MDL2 Assets":L"Segoe UI");
        t->font.height=(float)sizes[i];
        t->font.width=measure; t->font.userdata.ptr=t;
        t->align=j==1?DT_CENTER:j==2?DT_RIGHT:DT_LEFT;
    }
}
static int resize(int w,int h) {
    if(w<1||h<1||w>16384||h>16384) return 0;
    if(w==g.width && h==g.height) return 1;
    BITMAPINFO bi={0}; bi.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth=w; bi.bmiHeader.biHeight=-h;
    bi.bmiHeader.biPlanes=1; bi.bmiHeader.biBitCount=32;
    void *mem=NULL;
    HBITMAP next=CreateDIBSection(g.dc,&bi,DIB_RGB_COLORS,&mem,NULL,0);
    if(!next) return 0;
    HGDIOBJ previous=SelectObject(g.dc,next);
    if(!previous){DeleteObject(next);return 0;}
    if(g.bitmap) DeleteObject(previous); else g.original=previous;
    g.width=w;g.height=h;g.bitmap=next;g.pixels=mem;
    return 1;
}
static void shape(int x,int y,int w,int h,int radius,int thickness,struct nk_color c) {
    if(!c.a||!w||!h) return;
    int x1=px(x),y1=px(y),x2=px(x+w),y2=px(y+h);
    SetDCPenColor(g.dc,rgb(c));SetDCBrushColor(g.dc,rgb(c));
    if(thickness) {
        HGDIOBJ prev=SelectObject(g.dc,GetStockObject(NULL_BRUSH));
        RoundRect(g.dc,x1,y1,x2,y2,px(2*radius),px(2*radius));
        SelectObject(g.dc,prev);
    } else if(radius) {
        RoundRect(g.dc,x1,y1,x2,y2,px(2*radius),px(2*radius));
    } else {
        RECT r={x1,y1,x2,y2}; FillRect(g.dc,&r,(HBRUSH)GetStockObject(DC_BRUSH));
    }
}
static void paint(void) {
    const struct nk_command *cmd;
    int saved=SaveDC(g.dc);
    SelectObject(g.dc,GetStockObject(DC_PEN));SelectObject(g.dc,GetStockObject(DC_BRUSH));
    SetBkMode(g.dc,TRANSPARENT);
    nk_foreach(cmd,&g.ctx) {
        switch(cmd->type) {
        case NK_COMMAND_SCISSOR: {
            const struct nk_command_scissor *s=(const void*)cmd;
            SelectClipRgn(g.dc,NULL);
            IntersectClipRect(g.dc,px(s->x),px(s->y),px(s->x+s->w),px(s->y+s->h));
            break;
        }
        case NK_COMMAND_RECT_FILLED: {
            const struct nk_command_rect_filled *s=(const void*)cmd;
            shape(s->x,s->y,s->w,s->h,s->rounding,0,s->color);break;
        }
        case NK_COMMAND_RECT: {
            const struct nk_command_rect *s=(const void*)cmd;
            shape(s->x,s->y,s->w,s->h,s->rounding,1,s->color);break;
        }
        case NK_COMMAND_LINE: {
            const struct nk_command_line *s=(const void*)cmd;
            HPEN pen=CreatePen(PS_SOLID,px(s->line_thickness),rgb(s->color));
            HGDIOBJ old=SelectObject(g.dc,pen);
            MoveToEx(g.dc,px(s->begin.x),px(s->begin.y),NULL);
            LineTo(g.dc,px(s->end.x),px(s->end.y));
            SelectObject(g.dc,old);DeleteObject(pen);break;
        }
        case NK_COMMAND_TEXT: {
            const struct nk_command_text *s=(const void*)cmd;
            const Typeface *type=s->font->userdata.ptr;
            WCHAR w[2048];
            int n=MultiByteToWideChar(CP_UTF8,0,s->string,s->length,w,2048);
            if(!n) break;
            if(s->background.a) shape(s->x,s->y,s->w,s->h,0,0,s->background);
            SelectObject(g.dc,type->handle); SetTextColor(g.dc,rgb(s->foreground));
            RECT r={px(s->x),px(s->y),px(s->x+s->w),px(s->y+s->h)};
            DrawTextW(g.dc,w,n,&r,DT_NOPREFIX|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|type->align);
            break;
        }
        case NK_COMMAND_IMAGE: {
            const struct nk_command_image *s=(const void*)cmd;
            BITMAPINFO bi={0};bi.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
            bi.bmiHeader.biWidth=s->img.w;bi.bmiHeader.biHeight=-(int)s->img.h;
            bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;
            int x=px(s->x),y=px(s->y),w=px(s->x+s->w)-x,h=px(s->y+s->h)-y;
            int keep=SaveDC(g.dc);
            HRGN round=CreateRoundRectRgn(x,y,x+w+1,y+h+px(10),px(17),px(17));
            ExtSelectClipRgn(g.dc,round,RGN_AND);DeleteObject(round);
            SetStretchBltMode(g.dc,HALFTONE);SetBrushOrgEx(g.dc,0,0,NULL);
            StretchDIBits(g.dc,x,y,w,h,0,0,s->img.w,s->img.h,s->img.handle.ptr,&bi,DIB_RGB_COLORS,SRCCOPY);
            RestoreDC(g.dc,keep);break;
        }
        default:break;
        }
    }
    RestoreDC(g.dc,saved);
}
static void paste(nk_handle data,struct nk_text_edit *edit){
    (void)data;
    if(g.hidden||!OpenClipboard(g.window)) return;
    HANDLE h=GetClipboardData(CF_UNICODETEXT);
    const WCHAR *w=h?GlobalLock(h):NULL;
    if(w){
        size_t count=wcsnlen(w,min(GlobalSize(h)/sizeof(WCHAR),1000));
        char bytes[4096];
        int n=WideCharToMultiByte(CP_UTF8,0,w,(int)count,bytes,sizeof(bytes),NULL,NULL);
        if(n>0) nk_textedit_paste(edit,bytes,n);
        GlobalUnlock(h);
    }
    CloseClipboard();
}
int sx_copy(const char *text,int len) {
    if(g.hidden||len<=0||len>INT_MAX/2||!OpenClipboard(g.window)) return 0;
    int copied=0;
    int n=MultiByteToWideChar(CP_UTF8,0,text,len,NULL,0);
    HGLOBAL h=GlobalAlloc(GMEM_MOVEABLE,(n+1)*sizeof(WCHAR));
    WCHAR *w=h?GlobalLock(h):NULL;
    if(w) {
        MultiByteToWideChar(CP_UTF8,0,text,len,w,n); w[n]=0; GlobalUnlock(h);
        if(EmptyClipboard()&&SetClipboardData(CF_UNICODETEXT,h)){h=NULL;copied=1;}
    }
    if(h) GlobalFree(h);
    CloseClipboard();return copied;
}
static void copy_text(nk_handle data,const char *text,int len){(void)data; sx_copy(text,len);}
int sx_secret(char *target,int cap) {
    if(g.hidden||!OpenClipboard(g.window))return 0;
    HANDLE h=GetClipboardData(CF_UNICODETEXT);
    const WCHAR *w=h?GlobalLock(h):NULL;
    int n=0;
    if(w){
        size_t bound=min((size_t)cap,GlobalSize(h)/sizeof(WCHAR)),count=wcsnlen(w,bound);
        if(count>0&&count<bound)n=WideCharToMultiByte(CP_UTF8,0,w,(int)count,target,cap,NULL,NULL);
        GlobalUnlock(h);
    }
    CloseClipboard();return n;
}
void sx_style(int bg,int text,int border,int accent){
    struct nk_style_edit *e=&g.ctx.style.edit;
    e->normal=e->hover=e->active=nk_style_item_color(color(bg));
    e->text_normal=e->text_hover=e->text_active=color(text);
    e->selected_normal=e->selected_hover=color(accent);
    e->selected_text_normal=e->selected_text_hover=color(bg);
    e->cursor_normal=e->cursor_hover=color(accent);
    e->border_color=color(border);
}
static void character(unsigned ch) {
    if(ch>=0xd800&&ch<=0xdbff){g.high=ch;return;}
    if(ch>=0xdc00&&ch<=0xdfff) {
        if(!g.high) return;
        ch=0x10000+((g.high-0xd800)<<10)+(ch-0xdc00);
    }
    g.high=0;
    if(ch>=32&&ch!=127&&ch<=0x10ffff) nk_input_unicode(&g.ctx,ch);
}
static LRESULT CALLBACK procedure(HWND win,UINT msg,WPARAM key,LPARAM l) {
    switch(msg) {
    case WM_CLOSE: g.quit=1;return 0;
    case WM_ERASEBKGND:return 1;
    case WM_GETMINMAXINFO:
        ((MINMAXINFO*)l)->ptMinTrackSize=(POINT){px(980),px(660)};return 0;
    case WM_DPICHANGED: {
        RECT r=*(RECT*)l;g.dpi=HIWORD(key)/96.0f;
        make_fonts();
        SetWindowPos(win,NULL,r.left,r.top,r.right-r.left,r.bottom-r.top,SWP_NOZORDER|SWP_NOACTIVATE);
        return 0;
    }
    case WM_PAINT:{
        PAINTSTRUCT paint_info;HDC dc=BeginPaint(win,&paint_info);
        if(g.ready&&g.bitmap) BitBlt(dc,0,0,g.width,g.height,g.dc,0,0,SRCCOPY);
        EndPaint(win,&paint_info);return 0;
    }
    case WM_MOUSEWHEEL:g.frame.wheel+=GET_WHEEL_DELTA_WPARAM(key);return 0;
    case WM_LBUTTONDOWN:case WM_LBUTTONUP:
        if(!g.hidden) {if(msg==WM_LBUTTONDOWN)SetCapture(win);else ReleaseCapture();}
        nk_input_button(&g.ctx,NK_BUTTON_LEFT,dip(GET_X_LPARAM(l)),dip(GET_Y_LPARAM(l)),msg==WM_LBUTTONDOWN);return 0;
    case WM_MOUSEMOVE:
        nk_input_motion(&g.ctx,dip(GET_X_LPARAM(l)),dip(GET_Y_LPARAM(l)));return 0;
    case WM_CHAR:character((unsigned)key);return 0;
    case WM_UNICHAR:if(key==UNICODE_NOCHAR)return TRUE;character((unsigned)key);return 0;
    case WM_KILLFOCUS:g.high=0;nk_input_key(&g.ctx,NK_KEY_SHIFT,0);return 0;
    case WM_KEYDOWN:case WM_KEYUP:{
        int down=msg==WM_KEYDOWN,ctrl=(GetKeyState(VK_CONTROL)&0x8000)!=0;
        if(down) {
            if(ctrl&&key=='F')g.frame.action='F';
            if(key==VK_ESCAPE||key==VK_UP||key==VK_DOWN||key==VK_PRIOR||key==VK_NEXT||
                key==VK_HOME||key==VK_END||key==VK_F5||key==VK_RETURN)g.frame.action=(int)key;
        }
        switch(key) {
        case VK_SHIFT:nk_input_key(&g.ctx,NK_KEY_SHIFT,down);break;
        case VK_BACK:nk_input_key(&g.ctx,NK_KEY_BACKSPACE,down);break;
        case VK_DELETE:nk_input_key(&g.ctx,NK_KEY_DEL,down);break;
        case VK_LEFT:nk_input_key(&g.ctx,NK_KEY_LEFT,down);break;
        case VK_RIGHT:nk_input_key(&g.ctx,NK_KEY_RIGHT,down);break;
        case VK_HOME:nk_input_key(&g.ctx,NK_KEY_TEXT_LINE_START,down);break;
        case VK_END:nk_input_key(&g.ctx,NK_KEY_TEXT_LINE_END,down);break;
        case 'A':if((down&&ctrl)||nk_input_is_key_down(&g.ctx.input,NK_KEY_TEXT_SELECT_ALL))nk_input_key(&g.ctx,NK_KEY_TEXT_SELECT_ALL,down&&ctrl);break;
        case 'C':if((down&&ctrl)||nk_input_is_key_down(&g.ctx.input,NK_KEY_COPY))nk_input_key(&g.ctx,NK_KEY_COPY,down&&ctrl);break;
        case 'X':if((down&&ctrl)||nk_input_is_key_down(&g.ctx.input,NK_KEY_CUT))nk_input_key(&g.ctx,NK_KEY_CUT,down&&ctrl);break;
        case 'V':if((down&&ctrl)||nk_input_is_key_down(&g.ctx.input,NK_KEY_PASTE))nk_input_key(&g.ctx,NK_KEY_PASTE,down&&ctrl);break;
        }
        return 0;
    }
    }
    return DefWindowProcW(win,msg,key,l);
}

int sx_open(int hidden) {
    if(g.window) return 0;
    g.hidden=hidden;
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    g.dpi=hidden?1.0f:GetDpiForSystem()/96.0f;
    WNDCLASSW wc={0};
    wc.lpfnWndProc=procedure;wc.hInstance=GetModuleHandleW(NULL);
    wc.hCursor=LoadCursorW(NULL,IDC_ARROW);
    wc.hIcon=LoadIconW(wc.hInstance,MAKEINTRESOURCEW(1));
    wc.lpszClassName=L"ScoreExplorerNuklear";
    if(!RegisterClassW(&wc)&&GetLastError()!=ERROR_CLASS_ALREADY_EXISTS)return 0;
    g.dc=CreateCompatibleDC(NULL);
    if(!g.dc) return 0;
    make_fonts();
    if(!nk_init_default(&g.ctx,&g.fonts[2][0].font))return 0;
    g.ctx.clip.copy=copy_text;g.ctx.clip.paste=paste;
    g.ctx.style.window.padding=nk_vec2(0,0);
    g.ctx.style.window.spacing=nk_vec2(0,0);
    g.ctx.style.window.border=0;
    g.ctx.style.window.fixed_background=nk_style_item_color(color(0x2d394d));
    struct nk_style_edit *e=&g.ctx.style.edit;
    e->normal=e->hover=e->active=nk_style_item_color(color(0x252f40));
    e->text_normal=e->text_hover=e->text_active=color(0xfffaf8);
    e->selected_normal=e->selected_hover=color(0x515e78);
    e->cursor_normal=e->cursor_hover=color(0xff829a);
    e->rounding=6;e->padding=nk_vec2(9,6);e->border=1;e->border_color=color(0x455b76);
    g.window=CreateWindowExW(0,wc.lpszClassName,L"Score Explorer   \x00b7   Nuklear",WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,CW_USEDEFAULT,min(px(1450),GetSystemMetrics(SM_CXSCREEN)),min(px(940),GetSystemMetrics(SM_CYSCREEN)),
        NULL,NULL,wc.hInstance,NULL);
    if(!g.window)return 0;
    if(!hidden){ShowWindow(g.window,SW_SHOWNORMAL);UpdateWindow(g.window);}
    return 1;
}

void sx_close(void) {
    if(g.window)DestroyWindow(g.window);
    if(g.original)SelectObject(g.dc,g.original);
    if(g.bitmap)DeleteObject(g.bitmap);
    for(int i=0;i<12;i++)for(int j=0;j<3;j++)DeleteObject(g.fonts[i][j].handle);
    DeleteDC(g.dc);nk_free(&g.ctx);memset(&g,0,sizeof g);
}
int sx_begin(Input *input,int timeout,int width,int height) {
    MSG msg;RECT r;
    g.frame.action=0;g.frame.wheel=0;
    nk_input_begin(&g.ctx);
    if(!g.hidden) {
        do {
            if(timeout)MsgWaitForMultipleObjectsEx(0,NULL,timeout,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
            while(PeekMessageW(&msg,NULL,0,0,PM_REMOVE)) {
                TranslateMessage(&msg);DispatchMessageW(&msg);
                if(msg.message==WM_LBUTTONDOWN||msg.message==WM_LBUTTONUP)break;
            }
            if(g.quit)return 0;
            GetClientRect(g.window,&r);width=r.right;height=r.bottom;
            if(IsIconic(g.window))width=0;
            timeout=INFINITE;
        }while(width<1||height<1);
    } else {
        while(PeekMessageW(&msg,g.window,0,0,PM_REMOVE))DispatchMessageW(&msg);
    }
    if(!resize(width,height))return -1;
    nk_input_end(&g.ctx);
    g.frame.w=dip(width);g.frame.h=dip(height);
    g.frame.x=(int)g.ctx.input.mouse.pos.x;g.frame.y=(int)g.ctx.input.mouse.pos.y;
    g.frame.down=nk_input_is_mouse_down(&g.ctx.input,NK_BUTTON_LEFT);
    g.frame.clicked=nk_input_is_mouse_click_in_rect(&g.ctx.input,NK_BUTTON_LEFT,nk_rect(0,0,(float)g.frame.w,(float)g.frame.h));
    g.frame.ctrl=!g.hidden && (GetKeyState(VK_CONTROL)&0x8000)!=0;
    *input=g.frame;
    nk_begin(&g.ctx,"Score Explorer",nk_rect(0,0,(float)g.frame.w,(float)g.frame.h),
        NK_WINDOW_NO_SCROLLBAR|NK_WINDOW_BACKGROUND);
    g.canvas=nk_window_get_canvas(&g.ctx);
    nk_layout_space_begin(&g.ctx,NK_STATIC,(float)g.frame.h,128);
    return 1;
}
void sx_end(void) {
    nk_layout_space_end(&g.ctx);nk_end(&g.ctx);
    paint();nk_clear(&g.ctx);g.ready=1;
    if(!g.hidden){
        HDC display=GetDC(g.window);
        BitBlt(display,0,0,g.width,g.height,g.dc,0,0,SRCCOPY);
        ReleaseDC(g.window,display);
    }
    GdiFlush();
}
void sx_rect(Box b,int radius,int fill,int border) {
    if(fill>=0)nk_fill_rect(g.canvas,rect(b),(float)radius,color(fill));
    if(border>=0)nk_stroke_rect(g.canvas,rect(b),(float)radius,1,color(border));
}
void sx_line(Box a,int c,int thickness) {
    nk_stroke_line(g.canvas,(float)a.x,(float)a.y,(float)a.w,(float)a.h,(float)thickness,color(c));
}
void sx_clip(Box b){nk_push_scissor(g.canvas,rect(b));}
void sx_text(Box b,int index,int align,int c,const char *s,int n) {
    if(index<0||index>=12||align<0||align>2||!n||b.w<=0)return;
    Typeface *t=&g.fonts[index][align];
    nk_draw_text(g.canvas,rect(b),s,n,&t->font,nk_rgba(0,0,0,0),color(c));
}
void sx_image(Box b,const void *pixels,int w,int h){
    struct nk_image image=nk_image_ptr((void*)pixels);
    image.w=(unsigned short)w;image.h=(unsigned short)h;
    nk_draw_image(g.canvas,rect(b),&image,nk_white);
}
int sx_edit(Box b,char *s,int *len,int capacity,int focus) {
    nk_layout_space_push(&g.ctx,rect(b));
    if(focus)nk_edit_focus(&g.ctx,NK_EDIT_ALWAYS_INSERT_MODE);
    nk_flags r=nk_edit_string(&g.ctx,NK_EDIT_FIELD|NK_EDIT_CLIPBOARD|NK_EDIT_AUTO_SELECT|NK_EDIT_ALWAYS_INSERT_MODE,
        s,len,capacity,nk_filter_default);
    if(r&NK_EDIT_ACTIVE) {
        if(!g.hidden) {
            HIMC im=ImmGetContext(g.window);
            if(im){
                COMPOSITIONFORM cf={0};cf.dwStyle=CFS_POINT;
                cf.ptCurrentPos=(POINT){px(b.x),px(b.y+b.h)};
                ImmSetCompositionWindow(im,&cf);ImmReleaseContext(g.window,im);
            }
        }
        return 1;
    }
    return 0;
}
/* These messages go only to our own unshown HWND in diagnostics. */
void sx_simulate(int kind,int x,int y) {
    if(!g.hidden)return;
    if(kind==0)PostMessageW(g.window,WM_MOUSEMOVE,0,MAKELPARAM(x,y));
    if(kind==1||kind==2)PostMessageW(g.window,kind==1?WM_LBUTTONDOWN:WM_LBUTTONUP,0,MAKELPARAM(x,y));
    if(kind==3)PostMessageW(g.window,WM_CHAR,x,0);
    if(kind==4)PostMessageW(g.window,WM_KEYDOWN,x,0);
}
int sx_snapshot(void *target,size_t bytes) {
    if(!g.hidden||!g.pixels||bytes!=(size_t)g.width*g.height*4)return 0;
    memcpy(target,g.pixels,bytes);return 1;
}
unsigned sx_handles(void){return GetGuiResources(GetCurrentProcess(),GR_GDIOBJECTS);}
