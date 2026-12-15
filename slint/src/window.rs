//! Desktop presentation and event loop. Only visible rows enter the Slint model.
//! The diagnostic platform uses the same components and input callbacks, offscreen.
use slint::{
    Color, ComponentHandle, Image, LogicalPosition, Model, SharedPixelBuffer, SharedString, Timer,
    TimerMode, VecModel,
    platform::{
        self, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
    sync::Arc,
    time::Duration,
};
slint::include_modules!();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let w = (self.x + self.w).min(other.x + other.w) - x;
        let h = (self.y + self.h).min(other.y + other.h) - y;
        (w > 0 && h > 0).then(|| r(x, y, w, h))
    }
}

#[derive(Default, Clone, Copy)]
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
#[derive(Default)]
struct Events {
    input: Cell<Input>,
    edited: RefCell<Option<SharedString>>,
    wake: RefCell<Option<Box<dyn Fn()>>>,
}
impl Events {
    fn update(&self, f: impl FnOnce(&mut Input)) {
        let mut input = self.input.get();
        f(&mut input);
        self.input.set(input);
        if let Some(wake) = self.wake.borrow().as_deref() {
            wake();
        }
    }
    fn bind(self: &Rc<Self>, surface: &ExplorerWindow) {
        let events = self.clone();
        surface.on_pointer(move |kind, x, y, ctrl| {
            events.update(|i| {
                if i.clicked == 0 {
                    i.x = x;
                    i.y = y;
                    i.ctrl = ctrl.into();
                }
                if kind == 1 {
                    i.down = 1;
                    i.clicked = 1;
                }
                if kind == 2 {
                    i.down = 0;
                }
            })
        });
        let events = self.clone();
        surface.on_wheel(move |x, y, delta| {
            events.update(|i| {
                i.x = x;
                i.y = y;
                i.wheel = i
                    .wheel
                    .saturating_add((delta * 2.).round().clamp(-1800., 1800.) as i32);
            })
        });
        let events = self.clone();
        surface.on_action(move |key| events.update(|i| i.action = key));
        let events = self.clone();
        surface.on_changed_text(move |text| {
            events.edited.replace(Some(text));
            events.update(|_| {});
        });
        let events = self.clone();
        surface.on_resized(move || events.update(|_| {}));
    }
}

struct Offscreen;
impl platform::Platform for Offscreen {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}
struct Cover {
    source: std::sync::Weak<[u8]>,
    image: Image,
    visible: bool,
}
pub struct Window {
    surface: ExplorerWindow,
    events: Rc<Events>,
    model: Rc<VecModel<Node>>,
    frame: RefCell<Vec<Node>>,
    covers: Vec<Cover>,
    editing: Option<Rect>,
    clipboard: Option<arboard::Clipboard>,
    hidden: bool,
}
impl Window {
    pub fn open(hidden: bool) -> Result<Self, String> {
        if hidden {
            platform::set_platform(Box::new(Offscreen)).map_err(|e| e.to_string())?;
        }
        let surface =
            ExplorerWindow::new().map_err(|e| format!("Cannot create Slint window: {e}"))?;
        let model = Rc::new(VecModel::default());
        surface.set_nodes(model.clone().into());
        surface.set_mac(cfg!(target_os = "macos"));
        let events = Rc::new(Events::default());
        events.bind(&surface);
        if hidden {
            surface.show().map_err(|e| e.to_string())?;
        }
        Ok(Self {
            surface,
            events,
            model,
            frame: RefCell::new(Vec::with_capacity(400)),
            covers: Vec::new(),
            editing: None,
            clipboard: None,
            hidden,
        })
    }
    pub fn begin(&mut self, size: [i32; 2]) -> Ui<'_> {
        let window = self.surface.window();
        if self.hidden {
            window.set_size(slint::LogicalSize::new(size[0] as f32, size[1] as f32));
            platform::update_timers_and_animations();
        }
        let logical = window.size().to_logical(window.scale_factor());
        let mut i = self.events.input.get();
        i.w = logical.width.round() as i32;
        i.h = logical.height.round() as i32;
        self.events.input.set(Input {
            clicked: 0,
            wheel: 0,
            action: 0,
            ..i
        });
        let edit = self.events.edited.take();
        Ui {
            win: self,
            i,
            palette: crate::theme::get("bento"),
            editing: false,
            redraw: false,
            blocked: false,
            clip: Cell::new(r(0, 0, i.w, i.h)),
            hand: Cell::new(false),
            edit,
        }
    }
    pub fn simulate(&self, kind: i32, x: i32, y: i32) {
        let position = LogicalPosition::new(x as f32, y as f32);
        let button = platform::PointerEventButton::Left;
        let event = match kind {
            1 => WindowEvent::PointerPressed { position, button },
            2 => WindowEvent::PointerReleased { position, button },
            4 => {
                self.type_text("\u{1b}");
                return;
            }
            _ => WindowEvent::PointerMoved { position },
        };
        self.surface.window().dispatch_event(event);
    }
    pub fn type_text(&self, value: &str) {
        for ch in value.chars() {
            let text: SharedString = ch.to_string().into();
            self.surface
                .window()
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            self.surface
                .window()
                .dispatch_event(WindowEvent::KeyReleased { text });
        }
    }
    pub fn capture(&self, size: [i32; 2], path: &Path) -> Result<(), String> {
        let image = self
            .surface
            .window()
            .take_snapshot()
            .map_err(|e| e.to_string())?;
        if [image.width() as i32, image.height() as i32] != size {
            return Err("Unexpected captured window size".into());
        }
        image::save_buffer(
            path,
            image.as_bytes(),
            image.width(),
            image.height(),
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }
    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.hidden {
            return Err("Clipboard disabled during diagnostics".into());
        }
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        self.clipboard
            .as_mut()
            .ok_or_else(|| "Clipboard unavailable".into())
    }

    // A single-shot timer sleeps indefinitely once background work is complete.
    pub fn run(self, app: crate::App) -> Result<(), String> {
        let root = self.surface.clone_strong();
        let state = Rc::new(Controller {
            window: RefCell::new(self),
            app: RefCell::new(app),
            timer: Timer::default(),
        });
        let weak = Rc::downgrade(&state);
        state
            .window
            .borrow()
            .events
            .wake
            .replace(Some(Box::new(move || {
                if let Some(owner) = weak.upgrade() {
                    owner.schedule(0);
                }
            })));
        root.show().map_err(|e| e.to_string())?;
        state.schedule(0);
        let result = slint::run_event_loop().map_err(|e| e.to_string());
        state.timer.stop();
        state.app.borrow_mut().save();
        result
    }
}
struct Controller {
    window: RefCell<Window>,
    app: RefCell<crate::App>,
    timer: Timer,
}
impl Controller {
    fn schedule(self: &Rc<Self>, ms: i32) {
        if ms < 0 {
            return;
        }
        let weak = Rc::downgrade(self);
        self.timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(ms as u64),
            move || {
                let Some(owner) = weak.upgrade() else { return };
                let Ok(mut window) = owner.window.try_borrow_mut() else {
                    return;
                };
                let mut app = owner.app.borrow_mut();
                app.poll();
                let mut ui = window.begin([0, 0]);
                app.draw(&mut ui);
                drop(ui);
                owner.schedule(app.timeout());
            },
        );
    }
}

pub struct Ui<'a> {
    win: &'a mut Window,
    pub i: Input,
    palette: &'static crate::theme::Theme,
    pub editing: bool,
    pub redraw: bool,
    pub blocked: bool,
    clip: Cell<Rect>,
    hand: Cell<bool>,
    edit: Option<SharedString>,
}
impl Drop for Ui<'_> {
    fn drop(&mut self) {
        let surface = &self.win.surface;
        surface.set_hand(self.hand.get());
        if !self.editing && self.win.editing.take().is_some() {
            surface.set_typing(false);
            surface.invoke_end_edit();
        }
        self.win
            .covers
            .retain_mut(|item| std::mem::take(&mut item.visible));
        let model = &self.win.model;
        let nodes = self.win.frame.get_mut();
        let length = nodes.len();
        let previous = model.row_count();
        // Changing existing delegates preserves the text layout and image caches.
        for (index, node) in nodes.drain(..).enumerate() {
            if index >= previous {
                model.push(node);
            } else if model.row_data(index).as_ref() != Some(&node) {
                model.set_row_data(index, node);
            }
        }
        for index in (length..previous).rev() {
            model.remove(index);
        }
    }
}
fn rgb(c: i32) -> Color {
    if c < 0 {
        return Color::default();
    }
    let [_, red, green, blue] = c.to_be_bytes();
    Color::from_rgb_u8(red, green, blue)
}
impl Ui<'_> {
    pub fn theme(&mut self, id: &str) {
        self.palette = crate::theme::get(id);
        let c = &self.palette.colors;
        self.win.surface.set_canvas(rgb(c[0]));
        self.win.surface.set_ink(rgb(c[5]));
        self.win.surface.set_accent(rgb(c[8]));
    }
    pub fn paste_secret(&mut self) -> Result<String, String> {
        let text = self
            .win
            .clipboard()?
            .get_text()
            .map_err(|_| "Copy your Client Secret first.")?;
        let value = text.trim();
        if value.is_empty() || value.len() > 512 || value.contains(char::is_whitespace) {
            return Err("Copy just your Client Secret, then click Paste secret.".into());
        }
        Ok(value.into())
    }
    pub fn copy(&mut self, text: &str) -> Result<(), String> {
        self.win
            .clipboard()?
            .set_text(text)
            .map_err(|e| format!("Could not write to clipboard: {e}"))
    }
    pub fn hover(&self, b: Rect) -> bool {
        !self.blocked && self.clip.get().inside(self.i.x, self.i.y) && b.inside(self.i.x, self.i.y)
    }
    pub fn click(&mut self, b: Rect) -> bool {
        if !self.hover(b) {
            return false;
        }
        self.hand.set(true);
        if self.i.clicked == 0 {
            return false;
        }
        self.redraw = true;
        self.i.clicked = 0;
        true
    }
    pub fn clip(&self, b: Rect) {
        self.clip.set(b);
    }
    fn add(&self, b: Rect, mut node: Node) {
        let Some(clip) = self.clip.get().intersection(b) else {
            return;
        };
        node.crop_x = clip.x;
        node.crop_y = clip.y;
        node.crop_w = clip.w;
        node.crop_h = clip.h;
        if node.kind != NodeKind::Segment {
            node.left = b.x;
            node.top = b.y;
            node.w = b.w;
            node.h = b.h;
        }
        self.win.frame.borrow_mut().push(node);
    }
    pub fn swatch(&self, b: Rect, c: i32) {
        self.add(
            b,
            Node {
                kind: NodeKind::Panel,
                radius: 6,
                fill: rgb(c),
                ..Default::default()
            },
        );
    }
    pub fn rect(&self, b: Rect, radius: i32, fill: i32, border: i32) {
        self.add(
            b,
            Node {
                kind: NodeKind::Panel,
                radius,
                fill: rgb(self.palette.color(fill)),
                edge: rgb(self.palette.color(border)),
                ..Default::default()
            },
        );
    }
    pub fn line(&self, a: (i32, i32), b: (i32, i32), color: i32, thickness: i32) {
        let bounds = r(
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )
        .inset(-thickness);
        self.add(
            bounds,
            Node {
                kind: NodeKind::Segment,
                left: a.0,
                top: a.1,
                w: b.0,
                h: b.1,
                radius: thickness,
                fill: rgb(self.palette.color(color)),
                ..Default::default()
            },
        );
    }
    pub fn icon(&self, b: Rect, name: &str, color: i32) {
        let size = 18.min(b.w).min(b.h);
        self.add(
            r(b.x + (b.w - size) / 2, b.y + (b.h - size) / 2, size, size),
            Node {
                kind: NodeKind::Symbol,
                caption: name.into(),
                fill: rgb(self.palette.color(color)),
                ..Default::default()
            },
        );
    }
    pub fn text(&self, b: Rect, font: i32, align: i32, color: i32, text: &str) {
        if font == 10 {
            self.icon(b, text, color);
            return;
        }
        if text.is_empty() {
            return;
        }
        let size = [10, 11, 12, 13, 14, 15, 16, 19, 24, 32, 16, 20][font as usize];
        let weight = match font {
            7 => 700,
            4..=9 => 600,
            _ => 400,
        };
        self.add(
            b,
            Node {
                kind: NodeKind::Label,
                fill: rgb(self.palette.color(color)),
                size,
                weight,
                align,
                caption: text[..text.floor_char_boundary(1536)].into(),
                ..Default::default()
            },
        );
    }
    pub fn image(&mut self, b: Rect, data: &Arc<[u8]>, w: i32, h: i32) {
        if !(1..=4096).contains(&w)
            || !(1..=4096).contains(&h)
            || data.len() != (w * h * 4) as usize
        {
            return;
        }
        let key = Arc::downgrade(data);
        let artwork =
            if let Some(entry) = self.win.covers.iter_mut().find(|e| e.source.ptr_eq(&key)) {
                entry.visible = true;
                entry.image.clone()
            } else {
                let pixels = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    data.as_ref(),
                    w as u32,
                    h as u32,
                );
                let image = Image::from_rgba8(pixels);
                self.win.covers.push(Cover {
                    source: key,
                    image: image.clone(),
                    visible: true,
                });
                image
            };
        self.add(
            b,
            Node {
                kind: NodeKind::Cover,
                artwork,
                ..Default::default()
            },
        );
    }
    pub fn edit(&mut self, b: Rect, text: &mut String, hint: &str, focus: bool) -> bool {
        use crate::ui::{EDGE, MUTED, PINK, SIDE, TEXT};
        let start = !self.blocked && (focus || self.click(b));
        let active = start
            || (!self.blocked
                && self.win.editing == Some(b)
                && self.i.action != 27
                && self.i.action != 13
                && self.i.clicked == 0);
        self.rect(b, 6, SIDE, if active { PINK } else { EDGE });
        if !active {
            let empty = text.is_empty();
            self.text(
                r(b.x + 10, b.y, b.w - 16, b.h),
                2,
                0,
                if empty { MUTED } else { TEXT },
                if empty { hint } else { text },
            );
            return false;
        }
        self.editing = true;
        if start {
            self.win.editing = Some(b);
            let surface = &self.win.surface;
            surface.set_field_x(b.x);
            surface.set_field_y(b.y);
            surface.set_field_w(b.w);
            surface.set_field_h(b.h);
            surface.set_typing(true);
            surface.invoke_begin_edit(text.as_str().into());
            return false;
        }
        if let Some(value) = self.edit.take()
            && value.as_str() != text
        {
            text.clear();
            text.push_str(&value);
            self.redraw = true;
            return true;
        }
        false
    }
}
