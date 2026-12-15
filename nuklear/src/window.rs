//! The UI thread exclusively owns Nuklear. A frame borrows the window and
//! keeps each submitted thumbnail alive until GDI has consumed its commands.
use std::{
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn inset(self, n: i32) -> Self {
        r(self.x + n, self.y + n, self.w - 2 * n, self.h - 2 * n)
    }
    pub fn inside(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Input {
    pub w: i32,
    pub h: i32,
    pub x: i32,
    pub y: i32,
    pub wheel: i32,
    pub action: i32,
    pub clicked: i32,
    pub down: i32,
    pub ctrl: i32,
}
unsafe extern "C" {
    unsafe fn sx_open(hidden: i32) -> i32;
    unsafe fn sx_close();
    unsafe fn sx_begin(input: *mut Input, timeout: i32, width: i32, height: i32) -> i32;
    unsafe fn sx_end();
    unsafe fn sx_rect(b: Rect, radius: i32, fill: i32, border: i32);
    unsafe fn sx_line(b: Rect, color: i32, thickness: i32);
    unsafe fn sx_clip(b: Rect);
    unsafe fn sx_text(b: Rect, font: i32, align: i32, color: i32, text: *const u8, n: i32);
    unsafe fn sx_image(b: Rect, data: *const u8, w: i32, h: i32);
    unsafe fn sx_edit(b: Rect, text: *mut u8, len: *mut i32, cap: i32, focus: i32) -> i32;
    unsafe fn sx_simulate(kind: i32, x: i32, y: i32);
    unsafe fn sx_snapshot(target: *mut u8, len: usize) -> i32;
    unsafe fn sx_style(surface: i32, text: i32, border: i32, accent: i32);
    unsafe fn sx_secret(target: *mut u8, cap: i32) -> i32;
    unsafe fn sx_copy(text: *const u8, len: i32) -> i32;
    safe fn sx_handles() -> u32;
}

static OPEN: AtomicBool = AtomicBool::new(false);
pub struct Window {
    _ui_thread: std::marker::PhantomData<Rc<()>>,
    images: Vec<Arc<[u8]>>,
}
impl Window {
    pub fn open(hidden: bool) -> Result<Self, String> {
        OPEN.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "Only one Nuklear context can be active")?;
        // SAFETY: OPEN serializes creation and the owner cannot move across threads.
        if unsafe { sx_open(hidden.into()) } == 0 {
            OPEN.store(false, Ordering::Release);
            return Err("Could not initialize the native renderer".into());
        }
        Ok(Self {
            _ui_thread: Default::default(),
            images: Vec::new(),
        })
    }
    pub fn begin(&mut self, timeout: i32, size: [i32; 2]) -> Result<Option<Ui<'_>>, String> {
        let mut i = Input::default();
        // SAFETY: valid writable input, caller owns the unique live context.
        match unsafe { sx_begin(&mut i, timeout, size[0], size[1]) } {
            1 => Ok(Some(Ui {
                win: self,
                i,
                palette: crate::theme::get("bento"),
                editing: false,
                redraw: false,
                blocked: false,
            })),
            0 => Ok(None),
            _ => Err("Unable to allocate a window backbuffer".into()),
        }
    }
    pub fn simulate(&mut self, kind: i32, x: i32, y: i32) {
        // SAFETY: only posts to the owned hidden HWND, no external pointers.
        unsafe { sx_simulate(kind, x, y) }
    }
    pub fn handles(&self) -> u32 {
        sx_handles()
    }
    pub fn capture(&self, size: [i32; 2], path: &Path) -> Result<(), String> {
        let [w, h] = size.map(|n| n.clamp(1, 16384) as u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // SAFETY: C checks the exact byte length and only writes within this buffer.
        if unsafe { sx_snapshot(pixels.as_mut_ptr(), pixels.len()) } == 0 {
            return Err("Frame size mismatch".into());
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        image::save_buffer(path, &pixels, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: unique live context, every borrowed frame has ended.
        unsafe { sx_close() }
        OPEN.store(false, Ordering::Release);
    }
}
pub struct Ui<'a> {
    win: &'a mut Window,
    pub i: Input,
    palette: &'static crate::theme::Theme,
    pub editing: bool,
    pub redraw: bool,
    pub blocked: bool,
}
impl Drop for Ui<'_> {
    fn drop(&mut self) {
        // SAFETY: paired with sx_begin, all image pointers still refer to live Arcs.
        unsafe { sx_end() }
        self.win.images.clear();
    }
}
impl Ui<'_> {
    pub fn theme(&mut self, id: &str) {
        self.palette = crate::theme::get(id);
        let c = &self.palette.colors;
        // SAFETY: UI owns a live context. Parameters are RGB values.
        unsafe {
            sx_style(c[1], c[5], c[4], c[8]);
        }
    }
    pub fn paste_secret(&self) -> Result<String, String> {
        let mut bytes = [0u8; 512];
        // SAFETY: the buffer is writable for exactly the supplied size.
        let len = unsafe { sx_secret(bytes.as_mut_ptr(), bytes.len() as i32) };
        let value = std::str::from_utf8(&bytes[..(len as usize).min(bytes.len())])
            .unwrap_or("")
            .trim();
        if value.is_empty() || value.contains(char::is_whitespace) {
            return Err("Copy just your Client Secret, then click Paste secret.".into());
        }
        Ok(value.into())
    }
    pub fn copy(&self, text: &str) -> Result<(), String> {
        let n = i32::try_from(text.len()).map_err(|_| "Selection is too large")?;
        // SAFETY: Windows takes a separate copy of the provided UTF-8 bytes.
        if unsafe { sx_copy(text.as_ptr(), n) } != 0 {
            Ok(())
        } else {
            Err("Could not write to the clipboard.".into())
        }
    }
    pub fn swatch(&self, b: Rect, c: i32) {
        // SAFETY: active UI frame, by-value color outside the current palette.
        unsafe {
            sx_rect(b, 6, c, -1);
        }
    }
    pub fn hover(&self, b: Rect) -> bool {
        !self.blocked && b.inside(self.i.x, self.i.y)
    }
    pub fn click(&mut self, b: Rect) -> bool {
        if self.i.clicked != 0 && self.hover(b) {
            self.redraw = true;
            self.i.clicked = 0;
            true
        } else {
            false
        }
    }
    pub fn rect(&self, b: Rect, radius: i32, fill: i32, border: i32) {
        if b.w <= 0 || b.h <= 0 {
            return;
        }
        // SAFETY: value arguments, valid active frame.
        unsafe {
            sx_rect(
                b,
                radius,
                self.palette.color(fill),
                self.palette.color(border),
            )
        }
    }
    pub fn line(&self, a: (i32, i32), b: (i32, i32), color: i32, thickness: i32) {
        // SAFETY: value arguments, valid active frame.
        unsafe { sx_line(r(a.0, a.1, b.0, b.1), self.palette.color(color), thickness) }
    }
    pub fn clip(&self, b: Rect) {
        // SAFETY: value arguments, valid active frame.
        unsafe { sx_clip(b) }
    }
    pub fn text(&self, b: Rect, font: i32, align: i32, color: i32, text: &str) {
        let n = text.floor_char_boundary(1536);
        // SAFETY: nk_draw_text copies n UTF-8 bytes synchronously.
        unsafe {
            sx_text(
                b,
                font,
                align,
                self.palette.color(color),
                text.as_ptr(),
                n as i32,
            )
        }
    }
    pub fn image(&mut self, b: Rect, data: &Arc<[u8]>, w: i32, h: i32) {
        if !(1..=4096).contains(&w)
            || !(1..=4096).contains(&h)
            || data.len() != (w * h * 4) as usize
        {
            return;
        }
        self.win.images.push(data.clone());
        // SAFETY: pixel layout is validated above. Window retains the Arc until sx_end.
        unsafe { sx_image(b, data.as_ptr(), w, h) }
    }
    pub fn edit(&mut self, b: Rect, text: &mut String, hint: &str, focus: bool) -> bool {
        if self.blocked {
            self.rect(b, 6, 0x252f40, 0x455b76);
            self.text(
                r(b.x + 10, b.y, b.w - 16, b.h),
                2,
                0,
                0xb5c9e2,
                if text.is_empty() { hint } else { text },
            );
            return false;
        }
        let mut buf = [0u8; 1024];
        let count = text.floor_char_boundary(buf.len() - 1);
        buf[..count].copy_from_slice(&text.as_bytes()[..count]);
        let mut len = count as i32;
        // SAFETY: valid pointers to a bounded, initialized string and its byte count.
        // Nuklear borrows this buffer for the edit call and copies the drawn text.
        let active = unsafe {
            sx_edit(
                b,
                buf.as_mut_ptr(),
                &mut len,
                buf.len() as i32,
                focus.into(),
            )
        } != 0;
        self.editing |= active;
        if active {
            self.rect(b, 6, -1, 0xff829a);
        }
        let Ok(value) = std::str::from_utf8(&buf[..(len as usize).min(buf.len())]) else {
            return false;
        };
        if value.is_empty() && !active {
            self.text(r(b.x + 10, b.y, b.w - 15, b.h), 2, 0, 0x97adc8, hint);
        }
        let changed = active && value != text;
        if changed {
            text.clear();
            text.push_str(value);
            self.redraw = true;
        }
        changed
    }
}
