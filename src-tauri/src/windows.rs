//! The two windows: a widget beside the tray icon and a panel for everything longer.
//!
//! Windows are created only on worker threads. Creating one inside an event handler deadlocks on
//! Windows, because creation waits for the event loop that is running the handler.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::async_runtime::spawn_blocking;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};
use wavy_core::i18n::text;
use wavy_core::{Locale, Theme as Appearance};

use crate::lock;
use crate::tray::{self, Tray};

const PANEL: &str = "panel";

const WIDGET_WIDTH: f64 = 330.0;
const WIDGET_HEIGHT: f64 = 150.0;
const WIDGET_MAX_HEIGHT: f64 = 600.0;
/// Between the icon and the widget.
const GAP: f64 = 8.0;
/// WebView2 reports a focus loss while the focus moves from the window to the page inside it, and
/// again when it arrives. Only a loss that lasts this long is real. A press on the icon takes the
/// focus too, and has to arrive within this time to still find the widget open.
const FOCUS_SETTLES: Duration = Duration::from_millis(100);
const DRAG_STARTS: Duration = Duration::from_millis(250);
/// How long a closed panel stays hidden before it goes, so its page can send the last changes.
const PANEL_LINGERS: Duration = Duration::from_secs(1);
/// `--bg-tile` of each appearance, so opening or resizing the panel does not flash the other one.
const PANEL_DARK: Color = Color(0x1b, 0x1b, 0x1d, 0xff);
const PANEL_LIGHT: Color = Color(0xff, 0xff, 0xff, 0xff);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Panel {
    Onboarding,
    History,
    Settings,
}

impl Panel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Onboarding => "onboarding",
            Self::History => "history",
            Self::Settings => "settings",
        }
    }
}

#[derive(Default)]
pub struct Windows {
    /// Held while a window is being opened, so two requests cannot create the same one. Never
    /// taken on the main thread, which has to stay free to create the window.
    opening: Mutex<()>,
    /// The icon the widget is attached to. `None` when the system does not say where it is.
    icon: Mutex<Option<Area>>,
    widget: Mutex<Widget>,
    panel: Mutex<Option<Panel>>,
    /// The user closed the panel, and its page is finishing. Opening a panel again keeps it.
    panel_closing: AtomicBool,
    /// Onboarding just finished, so the widget opens when its panel is gone.
    first_look: AtomicBool,
}

impl Windows {
    /// The lock ends with `change`. Calling a window while holding it can deadlock: the call may
    /// wait for the main thread, whose event handlers take this lock.
    fn widget<T>(&self, change: impl FnOnce(&mut Widget) -> T) -> T {
        change(&mut lock(&self.widget))
    }

    /// Onboarding is done for the first time. A backup restored in Settings gets here too, and its
    /// owner knows where Wavy lives.
    pub fn onboarded(&self) {
        let here = *lock(&self.panel) == Some(Panel::Onboarding);
        self.first_look.store(here, Relaxed);
    }

    /// Whether the panel that closed leaves a new user with nothing on screen.
    fn panel_closed(&self) -> bool {
        let mut panel = lock(&self.panel);
        let first = self.first_look.swap(false, Relaxed) && *panel == Some(Panel::Onboarding);
        if first {
            // The news that onboarding is done may arrive once more, and must find it closed.
            *panel = None;
        }
        first
    }
}

/// What the widget is doing. It makes no window calls, so tests can try every order of events.
#[derive(Default)]
struct Widget {
    /// Numbers openings, drag starts and focus losses, so a late event cannot pass for a new one.
    count: u64,
    open: Option<Open>,
    /// The widget the press on the icon found on screen. The release closes it.
    pressed: Option<String>,
}

#[derive(Default, PartialEq, Eq)]
enum Drag {
    #[default]
    Idle,
    Starting(u64),
    Active,
}

struct Open {
    drag: Drag,
    /// Never used twice, so a request from a widget that is gone cannot touch the next one.
    label: String,
    visible: bool,
    /// The focus loss that still lasts.
    lost: Option<u64>,
    /// A form keeps the widget open when it loses the focus.
    form: bool,
    /// The reminder the widget stands in for, until the user touches it.
    reminder: Option<String>,
    /// A press that can drag happened, so a new position may be the user's choice.
    grabbed: bool,
    /// Where Wavy last put the widget.
    placed: Option<(f64, f64)>,
    /// Where the user dropped the widget. From then on it no longer follows the icon.
    dropped: Option<(f64, f64)>,
}

impl Widget {
    /// Starts a new widget and returns its label.
    fn begin(&mut self, reminder: Option<&str>) -> String {
        self.count += 1;
        let label = format!("widget-{}", self.count);
        self.open = Some(Open {
            label: label.clone(),
            visible: false,
            drag: Drag::default(),
            lost: None,
            form: false,
            reminder: reminder.map(str::to_owned),
            grabbed: false,
            placed: None,
            dropped: None,
        });
        label
    }

    fn current(&mut self, label: &str) -> Option<&mut Open> {
        self.open.as_mut().filter(|open| open.label == label)
    }

    /// Returns false when the widget was closed before it was on screen.
    fn shown(&mut self, label: &str) -> bool {
        self.current(label)
            .map(|open| open.visible = true)
            .is_some()
    }

    /// The user wants the widget, so neither an outdated reminder nor an earlier focus loss may
    /// close it.
    fn claim(&mut self) {
        if let Some(open) = &mut self.open {
            open.reminder = None;
            open.lost = None;
        }
    }

    /// The widget on screen, now also wanted by the user or by this reminder.
    fn reuse(&mut self, reminder: Option<&str>) -> Option<String> {
        let open = self.open.as_mut().filter(|open| open.visible)?;
        let label = open.label.clone();
        let in_use = open.reminder.is_none() && (open.lost.is_none() || open.form);
        match reminder {
            None => self.claim(),
            // Without an owner, a focus loss that is still settling would close it.
            Some(id) if !in_use => open.reminder = Some(id.to_owned()),
            Some(_) => {}
        }
        Some(label)
    }

    fn close(&mut self, label: &str) {
        if self.current(label).is_some() {
            self.open = None;
        }
    }

    fn close_any(&mut self) -> Option<String> {
        Some(self.open.take()?.label)
    }

    fn close_reminder(&mut self, id: &str) -> Option<String> {
        let owner = self.open.as_ref()?.reminder.as_deref();
        if owner == Some(id) {
            self.close_any()
        } else {
            None
        }
    }

    fn start_drag(&mut self, label: &str) -> Option<u64> {
        self.count += 1;
        let drag = self.count;
        let open = self.current(label)?;
        open.drag = Drag::Starting(drag);
        open.grabbed = true;
        open.lost = None;
        open.reminder = None;
        Some(drag)
    }

    /// Returns where the user dropped the widget, given where it is now.
    fn dropped(&mut self, label: &str, now: (f64, f64)) -> Option<(f64, f64)> {
        let open = self.current(label)?;
        // Converting between scales can shift a position by a pixel or two.
        let moved = |(x, y): (f64, f64)| (x - now.0).abs() > 3.0 || (y - now.1).abs() > 3.0;
        if open.grabbed && open.placed.is_some_and(moved) {
            open.dropped = Some(now);
        }
        open.dropped
    }

    fn placed(&mut self, label: &str, area: Area) {
        if let Some(open) = self.current(label) {
            open.placed = Some((area.x, area.y));
        }
    }

    fn end_drag_start(&mut self, drag: u64) {
        if let Some(open) = &mut self.open
            && open.drag == Drag::Starting(drag)
        {
            open.drag = Drag::Idle;
        }
    }

    /// Returns the focus loss to settle.
    fn focus(&mut self, label: &str, focused: bool) -> Option<u64> {
        self.count += 1;
        let loss = (!focused).then_some(self.count);
        let open = self.current(label)?;
        open.lost = None;
        if focused {
            open.reminder = None;
            // A click that starts a drag can raise Focused(true) before the move grab takes focus.
            if open.drag == Drag::Active {
                open.drag = Drag::Idle;
            }
        } else if open.drag != Drag::Idle {
            // Mutter takes focus for the duration of a Wayland move grab.
            open.drag = Drag::Active;
        } else {
            open.lost = loss;
        }
        open.lost
    }

    /// Returns the focus loss to settle, when a form that held the widget open is gone.
    fn set_form(&mut self, label: &str, form: bool) -> Option<u64> {
        let open = self.current(label)?;
        open.form = form;
        open.lost.filter(|_| !form)
    }

    /// Closes the widget if this focus loss still lasts.
    fn settle(&mut self, loss: u64) -> Option<String> {
        let open = self.open.as_ref()?;
        if open.lost != Some(loss)
            || open.drag != Drag::Idle
            || open.form
            || open.reminder.is_some()
        {
            return None;
        }
        self.close_any()
    }

    fn press(&mut self) {
        let open = self.open.as_ref().filter(|open| open.visible);
        self.pressed = open.map(|open| open.label.clone());
    }

    /// Returns the widget to close. `None` opens one. The second release of a double click comes
    /// without a press on Windows, so it opens too.
    fn release(&mut self) -> Option<String> {
        self.pressed.take()
    }
}

/// A rectangle in physical pixels of the virtual desktop. Monitors left of or above the main one
/// have negative coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Screen {
    full: Area,
    /// Without the taskbar or menu bar.
    work: Area,
    scale: f64,
}

impl Area {
    fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Squared distance from a point. Zero inside.
    fn distance(self, (x, y): (f64, f64)) -> f64 {
        let dx = x - x.clamp(self.x, self.x + self.width);
        let dy = y - y.clamp(self.y, self.y + self.height);
        dx * dx + dy * dy
    }
}

/// The monitor that holds the icon, or the nearest one.
///
/// macOS scales the position of each monitor by its own factor, so areas can overlap when the
/// factors differ. The icon is as tall as the menu bar it sits in, which tells them apart.
fn screen_of(icon: Area, screens: &[Screen]) -> Option<&Screen> {
    let center = icon.center();
    let bar_mismatch = |screen: &Screen| (screen.work.y - screen.full.y - icon.height).abs();
    screens.iter().min_by(|a, b| {
        a.full
            .distance(center)
            .total_cmp(&b.full.distance(center))
            .then_with(|| bar_mismatch(a).total_cmp(&bar_mismatch(b)))
    })
}

/// Menu bar managers for macOS hide an icon by pushing it far to the left of every monitor, and an
/// icon that was just created starts at the bottom of the main one. The widget then opens at the
/// right end of the main menu bar, where the icons are.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn or_menu_bar_end(icon: Area, screens: &[Screen]) -> Area {
    let x = icon.center().0;
    // The menu bar is always at the top. One that slid away is its own height above it.
    let seen = |screen: &Screen| {
        (screen.full.x..screen.full.x + screen.full.width).contains(&x)
            && (icon.y - screen.full.y).abs() <= icon.height
    };
    // The main monitor holds the origin.
    let main = screens
        .iter()
        .find(|screen| (screen.full.x, screen.full.y) == (0.0, 0.0));
    match main {
        Some(main) if !screens.iter().any(seen) => Area {
            x: main.full.width - icon.width,
            y: main.full.y,
            ..icon
        },
        _ => icon,
    }
}

/// Where a widget of this logical height goes. Calling it again with another height keeps the
/// edge nearest the icon where it was.
fn place(icon: Area, screen: &Screen, height: f64) -> Area {
    let width = (WIDGET_WIDTH * screen.scale).round();
    let height = (height * screen.scale).round();
    let gap = GAP * screen.scale;
    let (icon_x, icon_y) = icon.center();

    let x = icon_x - width / 2.0;
    let y = if icon_y > screen.full.center().1 {
        icon.y - gap - height
    } else {
        icon.y + icon.height + gap
    };
    inside(x, y, width, height, screen.work)
}

/// Where a widget that the user dropped at this position goes.
fn keep((x, y): (f64, f64), screen: &Screen, height: f64) -> Area {
    let width = (WIDGET_WIDTH * screen.scale).round();
    let height = (height * screen.scale).round();
    inside(x, y, width, height, screen.work)
}

fn inside(x: f64, y: f64, width: f64, height: f64, work: Area) -> Area {
    let fit = |at: f64, start: f64, room: f64, size: f64| {
        at.clamp(start, start + (room - size).max(0.0)).round()
    };
    Area {
        x: fit(x, work.x, work.width, width),
        y: fit(y, work.y, work.height, height),
        width,
        height,
    }
}

/// Opens the widget and gives it the focus. Works from any thread.
pub fn show_widget(app: &AppHandle) {
    // Before the wait for another thread, so a reminder answered meanwhile does not close it.
    app.state::<Windows>().widget(Widget::claim);
    tray::end_water_test(app, None);
    let app = app.clone();
    spawn_blocking(move || {
        if open_widget(&app, None).is_err() {
            tracing::error!("the widget could not be opened");
        }
    });
}

/// Shows the widget in place of a notification, without taking the focus. Returns false when it
/// was closed before the user could see it. Not for the main thread.
pub fn open_as_reminder(app: &AppHandle, notice_id: &str) -> tauri::Result<bool> {
    open_widget(app, Some(notice_id))
}

/// Closes the widget if it only stands in for this reminder and the user has not touched it.
pub fn close_reminder(app: &AppHandle, notice_id: &str) {
    let label = app
        .state::<Windows>()
        .widget(|widget| widget.close_reminder(notice_id));
    destroy(app, label);
}

fn open_widget(app: &AppHandle, reminder: Option<&str>) -> tauri::Result<bool> {
    let windows = app.state::<Windows>();
    let _opening = lock(&windows.opening);
    if let Some(label) = windows.widget(|widget| widget.reuse(reminder)) {
        if reminder.is_none()
            && let Some(window) = app.get_webview_window(&label)
        {
            window.set_focus()?;
        }
        return Ok(true);
    }
    let label = windows.widget(|widget| widget.begin(reminder));
    let shown = build_widget(app, &label, reminder.is_none());
    if !matches!(shown, Ok(true)) {
        // Failed, or closed meanwhile. A window that nobody sees must not stay.
        windows.widget(|widget| widget.close(&label));
        destroy(app, Some(label));
    }
    shown
}

fn build_widget(app: &AppHandle, label: &str, focus: bool) -> tauri::Result<bool> {
    let windows = app.state::<Windows>();
    let icon = app.try_state::<Tray>().and_then(|tray| icon_area(&tray));
    #[cfg(target_os = "macos")]
    let icon = match icon {
        Some(icon) => Some(or_menu_bar_end(icon, &screens(app)?)),
        None => None,
    };
    *lock(&windows.icon) = icon;

    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("widget.html".into()))
        .title("Wavy")
        .inner_size(WIDGET_WIDTH, WIDGET_HEIGHT)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // GTK ignores size changes of a fixed window. There, equal limits fix the size instead.
        .resizable(cfg!(target_os = "linux"))
        .visible(false)
        .focused(focus)
        // `focused(false)` covers only the creation. The later `show` would still activate it.
        .focusable(focus)
        .build()?;
    fit_widget(&window, icon, WIDGET_HEIGHT)?;
    if !windows.widget(|widget| widget.shown(label)) {
        return Ok(false);
    }
    window.show()?;
    if focus {
        window.set_focus()?;
    } else {
        window.set_focusable(true)?;
    }
    Ok(true)
}

pub fn start_dragging(window: &WebviewWindow) -> tauri::Result<()> {
    let windows = window.state::<Windows>();
    let Some(drag) = windows.widget(|widget| widget.start_drag(window.label())) else {
        return Ok(());
    };
    if let Err(error) = window.start_dragging() {
        windows.widget(|widget| widget.end_drag_start(drag));
        return Err(error);
    }
    // A click without a move grab may never produce a focus event.
    let app = window.app_handle().clone();
    spawn_blocking(move || {
        std::thread::sleep(DRAG_STARTS);
        app.state::<Windows>()
            .widget(|widget| widget.end_drag_start(drag));
    });
    Ok(())
}

/// Fits the widget to its content.
pub fn resize_widget(window: &WebviewWindow, height: f64, form: bool) -> tauri::Result<()> {
    let windows = window.state::<Windows>();
    let height = height.clamp(WIDGET_HEIGHT, WIDGET_MAX_HEIGHT);
    let loss = windows.widget(|widget| widget.set_form(window.label(), form));
    settle(window.app_handle(), loss);
    let icon = *lock(&windows.icon);
    fit_widget(window, icon, height)
}

fn fit_widget(window: &WebviewWindow, icon: Option<Area>, height: f64) -> tauri::Result<()> {
    let screens = screens(window.app_handle())?;
    match icon.and_then(|icon| Some((icon, screen_of(icon, &screens)?))) {
        Some((icon, screen)) => {
            let windows = window.state::<Windows>();
            let (position, size) = (window.outer_position()?, window.outer_size()?);
            let now = (position.x.into(), position.y.into());
            let dropped = windows.widget(|widget| widget.dropped(window.label(), now));
            let (area, scale) = match dropped {
                Some((x, y)) => {
                    let widget = Area {
                        x,
                        y,
                        width: size.width.into(),
                        height: size.height.into(),
                    };
                    let screen = screen_of(widget, &screens).unwrap_or(screen);
                    (keep((x, y), screen, height), screen.scale)
                }
                None => (place(icon, screen, height), screen.scale),
            };
            windows.widget(|widget| widget.placed(window.label(), area));
            move_to(window, area, scale)
        }
        None => {
            let size = LogicalSize::new(WIDGET_WIDTH, height);
            #[cfg(target_os = "linux")]
            {
                window.set_min_size(Some(size))?;
                window.set_max_size(Some(size))?;
            }
            window.set_size(size)
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn move_to(window: &WebviewWindow, area: Area, _scale: f64) -> tauri::Result<()> {
    let position = tauri::PhysicalPosition::new(area.x as i32, area.y as i32);
    let size = tauri::PhysicalSize::new(area.width as u32, area.height as u32);
    window.set_position(position)?;
    window.set_size(size)?;
    // Entering a monitor with another scale makes the system resize and shift the window.
    window.set_position(position)?;
    #[cfg(target_os = "windows")]
    window.set_size(size)?;
    Ok(())
}

/// macOS works in logical points. tao converts physical ones with the scale of the monitor the
/// window is on now, which is the wrong one before the move, so convert with the target's.
#[cfg(target_os = "macos")]
fn move_to(window: &WebviewWindow, area: Area, scale: f64) -> tauri::Result<()> {
    window.set_size(LogicalSize::new(area.width / scale, area.height / scale))?;
    window.set_position(tauri::LogicalPosition::new(area.x / scale, area.y / scale))
}

fn icon_area(tray: &Tray) -> Option<Area> {
    let rect = tray.rect()?;
    // The tray reports physical units already, so the scale given here changes nothing.
    let position = rect.position.to_physical::<f64>(1.0);
    let size = rect.size.to_physical::<f64>(1.0);
    let area = Area {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    (area.width > 0.0 && area.height > 0.0).then_some(area)
}

fn screens(app: &AppHandle) -> tauri::Result<Vec<Screen>> {
    let area = |position: &tauri::PhysicalPosition<i32>, size: &tauri::PhysicalSize<u32>| Area {
        x: position.x.into(),
        y: position.y.into(),
        width: size.width.into(),
        height: size.height.into(),
    };
    Ok(app
        .available_monitors()?
        .iter()
        .map(|monitor| Screen {
            full: area(monitor.position(), monitor.size()),
            work: area(&monitor.work_area().position, &monitor.work_area().size),
            scale: monitor.scale_factor(),
        })
        .collect())
}

/// The mouse button went down on the tray icon.
pub fn icon_pressed(app: &AppHandle) {
    app.state::<Windows>().widget(Widget::press);
}

/// The mouse button came up again: open the widget, or close the one that was open.
pub fn icon_released(app: &AppHandle) {
    let windows = app.state::<Windows>();
    match windows.widget(Widget::release) {
        None => show_widget(app),
        Some(label) => {
            tray::end_water_test(app, None);
            windows.widget(|widget| widget.close(&label));
            destroy(app, Some(label));
        }
    }
}

/// Opens a panel, or switches the open one. Works from any thread.
pub fn show_panel(app: &AppHandle, panel: Panel) {
    let app = app.clone();
    spawn_blocking(move || {
        if open_panel(&app, panel).is_err() {
            tracing::error!("the panel could not be opened");
        }
    });
}

/// Not for the main thread.
pub fn open_panel(app: &AppHandle, panel: Panel) -> tauri::Result<()> {
    let windows = app.state::<Windows>();
    let _opening = lock(&windows.opening);
    // The widget stays on top, so it would cover the panel.
    let widget = windows.widget(Widget::close_any);
    *lock(&windows.panel) = Some(panel);
    windows.panel_closing.store(false, Relaxed);
    let title = panel_title(crate::locale(app), panel);

    if let Some(window) = app.get_webview_window(PANEL) {
        destroy(app, widget);
        window.set_title(&title)?;
        window.emit_to(PANEL, "wavy://panel", panel)?;
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let url = format!("panel.html#{}", panel.as_str());
    let window = WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(440.0, 640.0)
        .min_inner_size(400.0, 480.0)
        .center()
        // Shown once the background is set: only the window knows the system's appearance.
        .visible(false)
        .build();
    // Only now: macOS identifies a window by its address. A panel created right after the widget is
    // gone can get the same one, and the widget's late `Destroyed` event would close it.
    destroy(app, widget);
    let window = window?;
    // Only cosmetic, so it must never leave the panel hidden.
    if paint_panel(&window, crate::theme(app)).is_err() {
        tracing::warn!("the panel background could not be set");
    }
    window.show()?;
    window.set_focus()
}

fn native(theme: Appearance) -> Option<Theme> {
    match theme {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    }
}

fn panel_color(theme: Theme) -> Color {
    match theme {
        Theme::Light => PANEL_LIGHT,
        _ => PANEL_DARK,
    }
}

/// Sets the appearance of every window, open or still to come. The webview's
/// `prefers-color-scheme`, the title bar and the native controls follow it.
pub fn apply_theme(app: &AppHandle, theme: Appearance) {
    app.set_theme(native(theme));
    // macOS raises no `ThemeChanged` for this, so `on_event` would not repaint the panel there.
    if let Some(window) = app.get_webview_window(PANEL) {
        let _ = paint_panel(&window, theme);
    }
}

fn paint_panel(window: &WebviewWindow, theme: Appearance) -> tauri::Result<()> {
    let shown = match native(theme) {
        Some(chosen) => chosen,
        None => window.theme()?,
    };
    window.set_background_color(Some(panel_color(shown)))
}

/// Follows a language change.
pub fn retitle_panel(app: &AppHandle, locale: Locale) {
    let panel = *lock(&app.state::<Windows>().panel);
    if let (Some(panel), Some(window)) = (panel, app.get_webview_window(PANEL)) {
        let _ = window.set_title(&panel_title(locale, panel));
    }
}

fn panel_title(locale: Locale, panel: Panel) -> String {
    text(locale, &format!("window.{}", panel.as_str()), &[])
}

/// Closes the window that asked for it.
pub fn close(window: &WebviewWindow) -> tauri::Result<()> {
    let windows = window.state::<Windows>();
    windows.widget(|widget| widget.close(window.label()));
    window.destroy()
}

fn destroy(app: &AppHandle, label: Option<String>) {
    if let Some(window) = label.and_then(|label| app.get_webview_window(&label)) {
        // Fails only when the window is gone already.
        let _ = window.destroy();
    }
}

/// Closes the widget unless the focus comes back in time.
fn settle(app: &AppHandle, loss: Option<u64>) {
    let Some(loss) = loss else {
        return;
    };
    let app = app.clone();
    spawn_blocking(move || {
        std::thread::sleep(FOCUS_SETTLES);
        let label = app.state::<Windows>().widget(|widget| widget.settle(loss));
        destroy(&app, label);
    });
}

/// The panel's events arrive here too and match no widget.
pub fn on_event(window: &Window, event: &WindowEvent) {
    let windows = window.state::<Windows>();
    match event {
        WindowEvent::Focused(focused) => {
            let loss = windows.widget(|widget| widget.focus(window.label(), *focused));
            settle(window.app_handle(), loss);
            // A widget that stands in for the test notification is opened by touching it.
            if *focused && window.label() != PANEL {
                tray::end_water_test(window.app_handle(), None);
            }
        }
        WindowEvent::CloseRequested { api, .. } if window.label() == PANEL => {
            // A change made during an earlier save waits in the page, which still has to send it.
            if window.hide().is_ok() {
                api.prevent_close();
                windows.panel_closing.store(true, Relaxed);
                let app = window.app_handle().clone();
                spawn_blocking(move || {
                    std::thread::sleep(PANEL_LINGERS);
                    let windows = app.state::<Windows>();
                    let _opening = lock(&windows.opening);
                    if windows.panel_closing.swap(false, Relaxed) {
                        destroy(&app, Some(PANEL.to_owned()));
                    }
                });
            }
        }
        WindowEvent::Destroyed if window.label() == PANEL => {
            if let Some(shell) = window.try_state::<crate::Shell>() {
                shell.engine.close_import_panel();
            }
            if windows.panel_closed() {
                show_widget(window.app_handle());
            }
        }
        WindowEvent::Destroyed => windows.widget(|widget| widget.close(window.label())),
        WindowEvent::ThemeChanged(theme) if window.label() == PANEL => {
            if let Some(panel) = window.app_handle().get_webview_window(PANEL) {
                let _ = panel.set_background_color(Some(panel_color(*theme)));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    /// 1920 × 1080 at 100% with a 48 px bar on one side.
    fn screen(bar: &str) -> Screen {
        let work = match bar {
            "bottom" => area(0.0, 0.0, 1920.0, 1032.0),
            "top" => area(0.0, 48.0, 1920.0, 1032.0),
            "left" => area(48.0, 0.0, 1872.0, 1080.0),
            _ => area(0.0, 0.0, 1872.0, 1080.0),
        };
        Screen {
            full: area(0.0, 0.0, 1920.0, 1080.0),
            work,
            scale: 1.0,
        }
    }

    #[test]
    fn sits_beside_the_icon_for_each_taskbar_side() {
        let small = |icon, bar| place(icon, &screen(bar), 150.0);
        // Bottom: above the icon and centred on it.
        assert_eq!(
            small(area(1500.0, 1040.0, 24.0, 32.0), "bottom"),
            area(1347.0, 882.0, 330.0, 150.0)
        );
        // Top: below the icon.
        assert_eq!(
            small(area(1500.0, 8.0, 24.0, 32.0), "top"),
            area(1347.0, 48.0, 330.0, 150.0)
        );
        // Left and right: against the bar, never over it.
        assert_eq!(small(area(12.0, 1000.0, 24.0, 24.0), "left").x, 48.0);
        assert_eq!(
            small(area(1884.0, 1000.0, 24.0, 24.0), "right").x,
            1872.0 - 330.0
        );
    }

    #[test]
    fn an_icon_in_the_overflow_keeps_the_widget_above_it() {
        // The overflow opens above the taskbar, so its icons are inside the work area.
        let placed = place(area(1800.0, 960.0, 40.0, 40.0), &screen("bottom"), 150.0);
        assert_eq!(placed, area(1590.0, 802.0, 330.0, 150.0));
    }

    #[test]
    fn growing_keeps_the_edge_nearest_the_icon() {
        let icon = area(1500.0, 1040.0, 24.0, 32.0);
        let bottom = |height| {
            let placed = place(icon, &screen("bottom"), height);
            placed.y + placed.height
        };
        assert_eq!(bottom(150.0), bottom(420.0));

        let icon = area(1500.0, 8.0, 24.0, 32.0);
        let top = |height| place(icon, &screen("top"), height).y;
        assert_eq!(top(150.0), top(420.0));
    }

    #[test]
    fn mixed_scales_and_negative_origins_use_the_icon_s_monitor() {
        let main = screen("bottom");
        let left = Screen {
            full: area(-2880.0, -300.0, 2880.0, 1800.0),
            work: area(-2880.0, -300.0, 2880.0, 1728.0),
            scale: 1.5,
        };
        let screens = [main.clone(), left.clone()];
        let icon = area(-200.0, 1440.0, 36.0, 48.0);

        assert_eq!(screen_of(icon, &screens), Some(&left));
        let placed = place(icon, &left, 150.0);
        // 330 × 150 at 150%, 12 px away, moved left because the monitor ends at x = 0.
        assert_eq!(placed, area(-495.0, 1203.0, 495.0, 225.0));

        let icon = area(1500.0, 1040.0, 24.0, 32.0);
        assert_eq!(screen_of(icon, &screens), Some(&main));
    }

    #[test]
    fn overlapping_macos_monitors_are_told_apart_by_the_menu_bar() {
        // A 1440-point screen at 200% and, to its right, a 1920-point one at 100%.
        let retina = Screen {
            full: area(0.0, 0.0, 2880.0, 1800.0),
            work: area(0.0, 48.0, 2880.0, 1752.0),
            scale: 2.0,
        };
        let external = Screen {
            full: area(1440.0, 0.0, 1920.0, 1080.0),
            work: area(1440.0, 24.0, 1920.0, 1056.0),
            scale: 1.0,
        };
        let screens = [retina.clone(), external.clone()];
        let icon = |size| area(2000.0, 0.0, size, size);
        assert_eq!(screen_of(icon(24.0), &screens), Some(&external));
        assert_eq!(screen_of(icon(48.0), &screens), Some(&retina));
    }

    #[test]
    fn a_hidden_macos_icon_opens_the_widget_at_the_end_of_the_menu_bar() {
        // Measured with the menu bar manager Ice on a 1366-point screen.
        let main = Screen {
            full: area(0.0, 0.0, 1366.0, 768.0),
            work: area(0.0, 25.0, 1366.0, 670.0),
            scale: 1.0,
        };
        let left = Screen {
            full: area(-1920.0, 0.0, 1920.0, 1080.0),
            work: area(-1920.0, 25.0, 1920.0, 1055.0),
            scale: 1.0,
        };
        let hidden = or_menu_bar_end(
            area(-4208.0, 0.0, 38.0, 24.0),
            &[left.clone(), main.clone()],
        );
        assert_eq!(hidden, area(1328.0, 0.0, 38.0, 24.0));
        assert_eq!(
            place(hidden, &main, 150.0),
            area(1036.0, 32.0, 330.0, 150.0)
        );

        // Where a new icon is until macOS puts it in the menu bar.
        let new = or_menu_bar_end(area(0.0, 744.0, 38.0, 24.0), &[left.clone(), main.clone()]);
        assert_eq!(new, hidden);

        // Icons in view stay where they are, also in a menu bar that slid away.
        for icon in [
            area(1000.0, -24.0, 38.0, 24.0),
            area(-300.0, 0.0, 38.0, 24.0),
        ] {
            assert_eq!(or_menu_bar_end(icon, &[left.clone(), main.clone()]), icon);
        }
    }

    #[test]
    fn a_widget_taller_than_the_screen_starts_at_its_top() {
        let short = Screen {
            full: area(0.0, 0.0, 800.0, 400.0),
            work: area(0.0, 0.0, 800.0, 360.0),
            scale: 1.0,
        };
        let placed = place(area(700.0, 368.0, 24.0, 24.0), &short, 600.0);
        assert_eq!((placed.x, placed.y), (470.0, 0.0));
    }

    #[test]
    fn the_widget_opens_once_when_onboarding_closes() {
        let windows = Windows::default();
        *lock(&windows.panel) = Some(Panel::Onboarding);
        assert!(!windows.panel_closed(), "closed before the end");

        windows.onboarded();
        assert!(windows.panel_closed());
        assert!(!windows.panel_closed());
    }

    #[test]
    fn the_widget_opens_once_after_setup_and_autostart_is_set_once() {
        let windows = Windows::default();
        *lock(&windows.panel) = Some(Panel::Onboarding);
        let done = AtomicBool::new(false);
        // The command marks it before it answers, so the panel cannot close first.
        assert!(crate::finish_onboarding(&done, &windows, true));
        assert!(windows.panel_closed());
        // A backup restored later does not count as a new setup.
        assert!(!crate::finish_onboarding(&done, &windows, true));
        assert!(!windows.panel_closed());
        // After an erase, setup starts over.
        assert!(!crate::finish_onboarding(&done, &windows, false));
        assert!(crate::finish_onboarding(&done, &windows, true));
    }

    #[test]
    fn the_widget_stays_closed_after_a_restore_or_another_panel() {
        let windows = Windows::default();
        *lock(&windows.panel) = Some(Panel::Settings);
        windows.onboarded();
        assert!(!windows.panel_closed(), "restored in Settings");

        *lock(&windows.panel) = Some(Panel::Onboarding);
        windows.onboarded();
        *lock(&windows.panel) = Some(Panel::History);
        assert!(!windows.panel_closed(), "the user went on to another panel");
    }

    fn on_screen(reminder: Option<&str>) -> (Widget, String) {
        let mut widget = Widget::default();
        let label = open(&mut widget, reminder);
        (widget, label)
    }

    fn open(widget: &mut Widget, reminder: Option<&str>) -> String {
        let label = widget.begin(reminder);
        assert!(widget.shown(&label));
        label
    }

    #[test]
    fn a_click_on_the_icon_toggles_the_widget() {
        let mut widget = Widget::default();
        widget.press();
        assert_eq!(widget.release(), None, "closed: opens");

        let (mut widget, label) = on_screen(None);
        widget.press();
        assert_eq!(widget.release(), Some(label.clone()), "open: closes");

        // The press took the focus, and a long one outlasts the time the focus settles in.
        let loss = widget.focus(&label, false).unwrap();
        widget.press();
        assert_eq!(widget.settle(loss), Some(label.clone()));
        assert_eq!(widget.release(), Some(label), "must not open it again");
        assert_eq!(widget.release(), None);
    }

    #[test]
    fn a_release_never_closes_a_widget_the_press_did_not_see() {
        let (mut widget, old) = on_screen(Some("n"));
        widget.press();
        assert_eq!(widget.close_reminder("n"), Some(old.clone()));
        let new = open(&mut widget, None);
        let pressed = widget.release().unwrap();
        assert_eq!(pressed, old);
        widget.close(&pressed);
        assert_eq!(widget.close_any(), Some(new));
    }

    #[test]
    fn a_focus_loss_before_the_click_does_not_eat_it() {
        let (mut widget, label) = on_screen(None);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(loss), Some(label));
        widget.press();
        assert_eq!(widget.release(), None);
    }

    #[test]
    fn a_double_click_opens_on_both_systems() {
        // Windows reports the second press as a double click, which is not a press.
        let mut widget = Widget::default();
        widget.press();
        assert_eq!(widget.release(), None);
        assert_eq!(widget.release(), None);

        // macOS may report it as a press while the widget is still being built.
        let mut widget = Widget::default();
        widget.press();
        assert_eq!(widget.release(), None);
        widget.begin(None);
        widget.press();
        assert_eq!(widget.release(), None);
    }

    #[test]
    fn a_drag_keeps_the_widget_open_until_focus_returns_and_is_lost_again() {
        let (mut widget, label) = on_screen(Some("n"));
        let pending = widget.focus(&label, false).unwrap();
        let drag = widget.start_drag(&label).unwrap();
        assert_eq!(widget.close_reminder("n"), None);
        assert_eq!(widget.focus(&label, false), None);
        widget.end_drag_start(drag);
        assert_eq!(widget.focus(&label, false), None);
        assert_eq!(widget.settle(pending), None);
        assert_eq!(widget.focus(&label, true), None);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(loss), Some(label));
    }

    #[test]
    fn a_dropped_widget_stays_where_the_user_left_it() {
        let (mut widget, label) = on_screen(None);
        widget.placed(&label, area(1347.0, 882.0, 330.0, 150.0));
        assert_eq!(widget.dropped(&label, (900.0, 500.0)), None, "no drag");

        widget.start_drag(&label).unwrap();
        assert_eq!(widget.dropped(&label, (1348.0, 882.0)), None, "a click");
        let drop = Some((900.0, 960.0));
        assert_eq!(widget.dropped(&label, (900.0, 960.0)), drop);

        // The open drawer moves it up to fit. Closing the drawer brings it back.
        let tall = keep((900.0, 960.0), &screen("bottom"), 400.0);
        assert_eq!(tall, area(900.0, 632.0, 330.0, 400.0));
        widget.placed(&label, tall);
        assert_eq!(widget.dropped(&label, (900.0, 632.0)), drop);

        // The next widget opens beside the icon again.
        let label = open(&mut widget, None);
        assert_eq!(widget.dropped(&label, (900.0, 632.0)), None);
    }

    #[test]
    fn a_click_without_a_drag_allows_the_next_focus_loss_to_close_the_widget() {
        let (mut widget, label) = on_screen(None);
        let drag = widget.start_drag(&label).unwrap();
        widget.end_drag_start(drag);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(loss), Some(label));
    }

    #[test]
    fn a_focus_bounce_before_the_move_grab_still_keeps_the_widget_open() {
        let (mut widget, label) = on_screen(None);
        let drag = widget.start_drag(&label).unwrap();
        assert_eq!(widget.focus(&label, true), None);
        assert_eq!(widget.focus(&label, false), None);
        widget.end_drag_start(drag);
        assert_eq!(widget.focus(&label, true), None);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(loss), Some(label));
    }

    #[test]
    fn only_a_focus_loss_that_lasts_closes_the_widget() {
        let (mut widget, label) = on_screen(None);
        let first = widget.focus(&label, false).unwrap();
        assert_eq!(widget.focus(&label, true), None);
        let second = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(first), None, "the second loss is newer");
        assert_eq!(widget.settle(second), Some(label));
    }

    #[test]
    fn a_form_that_closes_without_the_focus_takes_the_widget_along() {
        let (mut widget, label) = on_screen(None);
        assert_eq!(widget.set_form(&label, true), None);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.settle(loss), None);
        assert_eq!(widget.set_form(&label, false), Some(loss));
        assert_eq!(widget.settle(loss), Some(label.clone()));

        // With the focus, it stays.
        let (mut widget, label) = on_screen(None);
        widget.set_form(&label, true);
        assert_eq!(widget.set_form(&label, false), None);
    }

    #[test]
    fn a_widget_closed_while_it_is_built_never_counts_as_shown() {
        let mut widget = Widget::default();
        let label = widget.begin(Some("n"));
        assert_eq!(widget.reuse(Some("n")), None, "still hidden");
        assert_eq!(widget.close_reminder("n"), Some(label.clone()));
        assert!(!widget.shown(&label));
        assert_eq!(widget.reuse(Some("n")), None);
    }

    #[test]
    fn late_requests_of_a_closed_widget_leave_the_next_one_alone() {
        let (mut widget, old) = on_screen(None);
        let loss = widget.focus(&old, false).unwrap();
        widget.close(&old);
        let new = open(&mut widget, Some("n"));

        assert_eq!(widget.focus(&old, true), None);
        assert_eq!(widget.settle(loss), None);
        assert_eq!(widget.set_form(&old, true), None);
        widget.close(&old);
        assert_eq!(widget.close_reminder("n"), Some(new));
    }

    #[test]
    fn an_answered_reminder_closes_only_a_widget_nobody_uses() {
        let (mut widget, label) = on_screen(Some("n"));
        assert_eq!(widget.close_reminder("other"), None);
        assert_eq!(widget.close_reminder("n"), Some(label));

        // The user focused it first.
        let (mut widget, label) = on_screen(Some("n"));
        widget.focus(&label, true);
        assert_eq!(widget.close_reminder("n"), None);

        // The user asked for it while it was being built, before any focus event.
        let mut widget = Widget::default();
        let label = widget.begin(Some("n"));
        widget.claim();
        assert_eq!(widget.close_reminder("n"), None);
        assert!(widget.shown(&label));
    }

    #[test]
    fn a_reminder_keeps_a_widget_that_was_about_to_close() {
        let (mut widget, label) = on_screen(None);
        let loss = widget.focus(&label, false).unwrap();
        assert_eq!(widget.reuse(Some("n")), Some(label.clone()));
        assert_eq!(widget.settle(loss), None);
        assert_eq!(widget.close_reminder("n"), Some(label));

        // One the user is typing in is not the reminder's to close.
        let (mut widget, label) = on_screen(None);
        assert_eq!(widget.reuse(Some("n")), Some(label));
        assert_eq!(widget.close_reminder("n"), None);
    }
}
