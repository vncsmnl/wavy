//! The two windows: `widget` beside the tray icon and `panel` for everything longer.
//!
//! Windows are created only on worker threads. Creating one inside an event handler deadlocks on
//! Windows, because creation waits for the event loop that is running the handler.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::spawn_blocking;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use wavy_core::Locale;
use wavy_core::i18n::text;

use crate::lock;
use crate::tray::Tray;

pub const WIDGET: &str = "widget";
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
/// How long a closed window may take to disappear before opening another counts as failed.
const CLOSES_WITHIN: Duration = Duration::from_secs(2);
/// The panel's own background, so opening it does not flash white.
const PANEL_COLOR: Color = Color(0x1b, 0x1b, 0x1d, 0xff);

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
    widget: Mutex<Widget<WebviewWindow>>,
    panel: Mutex<Option<Panel>>,
}

impl Windows {
    /// The lock ends with `change`. Calling a window while holding it can deadlock: the call may
    /// wait for the main thread, whose event handlers take this lock.
    fn widget<T>(&self, change: impl FnOnce(&mut Widget<WebviewWindow>) -> T) -> T {
        change(&mut lock(&self.widget))
    }
}

/// What the widget is doing. It makes no window calls, so tests can try every order of events.
struct Widget<W> {
    /// Tells one widget from the next, because they all have the same label. An event of a window
    /// that is gone must not touch the one that replaced it.
    number: u64,
    open: Option<Open<W>>,
    /// The press on the icon found the widget on screen, so the release closes it.
    press_closes: bool,
}

struct Open<W> {
    /// `None` until the system has created it.
    window: Option<W>,
    visible: bool,
    focused: bool,
    /// A form keeps the widget open when it loses the focus.
    form: bool,
    /// The reminder the widget stands in for, until the user touches it.
    reminder: Option<String>,
}

impl<W> Default for Widget<W> {
    fn default() -> Self {
        Self {
            number: 0,
            open: None,
            press_closes: false,
        }
    }
}

impl<W: Clone> Widget<W> {
    /// Starts a new widget and returns its number.
    fn begin(&mut self, reminder: Option<&str>) -> u64 {
        self.number += 1;
        self.open = Some(Open {
            window: None,
            visible: false,
            focused: reminder.is_none(),
            form: false,
            reminder: reminder.map(str::to_owned),
        });
        self.number
    }

    fn current(&mut self, number: u64) -> Option<&mut Open<W>> {
        self.open.as_mut().filter(|_| self.number == number)
    }

    /// Returns false when the widget was closed while the system created its window.
    fn built(&mut self, number: u64, window: &W) -> bool {
        let open = self.current(number);
        open.map(|open| open.window = Some(window.clone()))
            .is_some()
    }

    /// Returns false when the widget was closed before it was on screen.
    fn shown(&mut self, number: u64) -> bool {
        self.current(number)
            .map(|open| open.visible = true)
            .is_some()
    }

    /// The user wants the widget, so neither an outdated reminder nor an earlier focus loss may
    /// close it.
    fn claim(&mut self) {
        if let Some(open) = &mut self.open {
            open.reminder = None;
            open.focused = true;
        }
    }

    /// The widget on screen, now also wanted by the user or by this reminder.
    fn reuse(&mut self, reminder: Option<&str>) -> Option<W> {
        let open = self.open.as_mut().filter(|open| open.visible)?;
        let in_use = open.reminder.is_none() && (open.focused || open.form);
        match reminder {
            None => self.claim(),
            // Without an owner, a focus loss that is still settling would close it.
            Some(id) if !in_use => open.reminder = Some(id.to_owned()),
            Some(_) => {}
        }
        self.open.as_ref()?.window.clone()
    }

    fn close(&mut self) -> Option<W> {
        self.open.take()?.window
    }

    fn close_number(&mut self, number: u64) -> Option<W> {
        self.current(number)?;
        self.close()
    }

    fn close_reminder(&mut self, id: &str) -> Option<W> {
        let owner = self.open.as_ref()?.reminder.as_deref();
        if owner == Some(id) {
            self.close()
        } else {
            None
        }
    }

    fn focus(&mut self, number: u64, focused: bool) {
        if let Some(open) = self.current(number) {
            open.focused = focused;
            if focused {
                open.reminder = None;
            }
        }
    }

    /// Closes the widget if the focus is still elsewhere.
    fn settle(&mut self, number: u64) -> Option<W> {
        let open = self.current(number)?;
        if open.focused || open.form || open.reminder.is_some() {
            return None;
        }
        self.close()
    }

    fn press(&mut self) {
        self.press_closes = self.open.as_ref().is_some_and(|open| open.visible);
    }

    /// Returns true when the widget should open. The second release of a double click comes
    /// without a press on Windows, so it opens too.
    fn release(&mut self) -> bool {
        !std::mem::take(&mut self.press_closes)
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
    let fit = |at: f64, start: f64, room: f64, size: f64| {
        at.clamp(start, start + (room - size).max(0.0)).round()
    };
    let work = screen.work;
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
    destroy(
        app.state::<Windows>()
            .widget(|widget| widget.close_reminder(notice_id)),
    );
}

fn open_widget(app: &AppHandle, reminder: Option<&str>) -> tauri::Result<bool> {
    let windows = app.state::<Windows>();
    let _opening = lock(&windows.opening);
    if let Some(window) = windows.widget(|widget| widget.reuse(reminder)) {
        if reminder.is_none() {
            window.set_focus()?;
        }
        return Ok(true);
    }

    // A closed window keeps its label until the main thread has removed it.
    let started = Instant::now();
    while app.get_webview_window(WIDGET).is_some() && started.elapsed() < CLOSES_WITHIN {
        std::thread::sleep(Duration::from_millis(10));
    }
    let number = windows.widget(|widget| widget.begin(reminder));
    let shown = build_widget(app, number, reminder.is_none());
    if shown.is_err() {
        // A hidden window left behind would block every later one.
        destroy(windows.widget(|widget| widget.close_number(number)));
    }
    shown
}

fn build_widget(app: &AppHandle, number: u64, focus: bool) -> tauri::Result<bool> {
    let windows = app.state::<Windows>();
    let icon = app.try_state::<Tray>().and_then(|tray| icon_area(&tray));
    *lock(&windows.icon) = icon;

    let window = WebviewWindowBuilder::new(app, WIDGET, WebviewUrl::App("widget.html".into()))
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
    let handle = app.clone();
    window.on_window_event(move |event| on_event(&handle, number, event));
    if !windows.widget(|widget| widget.built(number, &window)) {
        window.destroy()?;
        return Ok(false);
    }
    fit_widget(&window, icon, WIDGET_HEIGHT)?;
    window.show()?;
    if focus {
        window.set_focus()?;
    } else {
        window.set_focusable(true)?;
    }
    Ok(windows.widget(|widget| widget.shown(number)))
}

/// Fits the widget to its content.
pub fn resize_widget(window: &WebviewWindow, height: f64) -> tauri::Result<()> {
    let windows = window.state::<Windows>();
    let height = height.clamp(WIDGET_HEIGHT, WIDGET_MAX_HEIGHT);
    windows.widget(|widget| {
        if let Some(open) = &mut widget.open {
            open.form = height > WIDGET_HEIGHT;
        }
    });
    let icon = *lock(&windows.icon);
    fit_widget(window, icon, height)
}

fn fit_widget(window: &WebviewWindow, icon: Option<Area>, height: f64) -> tauri::Result<()> {
    let screens = screens(window.app_handle())?;
    match icon.and_then(|icon| Some((icon, screen_of(icon, &screens)?))) {
        Some((icon, screen)) => move_to(window, place(icon, screen, height), screen.scale),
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
    window.set_position(position)?;
    window.set_size(tauri::PhysicalSize::new(
        area.width as u32,
        area.height as u32,
    ))?;
    // Entering a monitor with another scale makes the system resize and shift the window.
    window.set_position(position)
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
    if app.state::<Windows>().widget(Widget::release) {
        show_widget(app);
    } else {
        close_widget(app);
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
    close_widget(app);
    *lock(&windows.panel) = Some(panel);
    let title = panel_title(crate::locale(app), panel);

    if let Some(window) = app.get_webview_window(PANEL) {
        window.set_title(&title)?;
        window.emit_to(PANEL, "wavy://panel", panel)?;
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    let url = format!("panel.html#{}", panel.as_str());
    WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(440.0, 640.0)
        .min_inner_size(400.0, 480.0)
        .center()
        .theme(Some(Theme::Dark))
        .background_color(PANEL_COLOR)
        .build()?
        .set_focus()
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
    if window.label() == WIDGET {
        // A late request may come from a widget that was replaced already. Closing both keeps the
        // state and the screen the same.
        close_widget(window.app_handle());
    }
    window.destroy()
}

fn close_widget(app: &AppHandle) {
    destroy(app.state::<Windows>().widget(Widget::close));
}

fn destroy(window: Option<WebviewWindow>) {
    if let Some(window) = window {
        // Fails only when the window is gone already.
        let _ = window.destroy();
    }
}

fn on_event(app: &AppHandle, number: u64, event: &WindowEvent) {
    let windows = app.state::<Windows>();
    match event {
        WindowEvent::Focused(focused) => {
            windows.widget(|widget| widget.focus(number, *focused));
            if !focused {
                let app = app.clone();
                spawn_blocking(move || {
                    std::thread::sleep(FOCUS_SETTLES);
                    let windows = app.state::<Windows>();
                    destroy(windows.widget(|widget| widget.settle(number)));
                });
            }
        }
        WindowEvent::Destroyed => {
            windows.widget(|widget| widget.close_number(number));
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
    fn a_widget_taller_than_the_screen_starts_at_its_top() {
        let short = Screen {
            full: area(0.0, 0.0, 800.0, 400.0),
            work: area(0.0, 0.0, 800.0, 360.0),
            scale: 1.0,
        };
        let placed = place(area(700.0, 368.0, 24.0, 24.0), &short, 600.0);
        assert_eq!((placed.x, placed.y), (470.0, 0.0));
    }

    /// A widget on screen, whose window is called `name`.
    fn on_screen(name: &'static str, reminder: Option<&str>) -> (Widget<&'static str>, u64) {
        let mut widget = Widget::default();
        let number = widget.begin(reminder);
        assert!(widget.built(number, &name) && widget.shown(number));
        (widget, number)
    }

    #[test]
    fn a_click_on_the_icon_toggles_the_widget() {
        let mut widget = Widget::<&str>::default();
        widget.press();
        assert!(widget.release(), "closed: opens");

        let (mut widget, number) = on_screen("a", None);
        widget.press();
        assert!(!widget.release(), "open: closes");

        // The press took the focus, and a long one outlasts the time the focus settles in.
        widget.focus(number, false);
        widget.press();
        assert_eq!(widget.settle(number), Some("a"));
        assert!(!widget.release(), "closed by this press: stays closed");
        assert!(widget.release());
    }

    #[test]
    fn a_focus_loss_before_the_click_does_not_eat_it() {
        let (mut widget, number) = on_screen("a", None);
        widget.focus(number, false);
        assert_eq!(widget.settle(number), Some("a"));
        widget.press();
        assert!(widget.release());
    }

    #[test]
    fn a_double_click_opens_on_both_systems() {
        // Windows reports the second press as a double click, which is not a press.
        let mut widget = Widget::<&str>::default();
        widget.press();
        assert!(widget.release());
        assert!(widget.release());

        // macOS may report it as a press while the widget is still being built.
        let mut widget = Widget::<&str>::default();
        widget.press();
        assert!(widget.release());
        widget.begin(None);
        widget.press();
        assert!(widget.release());
    }

    #[test]
    fn a_widget_closed_while_it_is_built_never_counts_as_shown() {
        let mut widget = Widget::default();
        let number = widget.begin(Some("n"));
        assert_eq!(widget.close(), None);
        assert!(!widget.built(number, &"a"));

        let number = widget.begin(Some("n"));
        assert!(widget.built(number, &"b"));
        assert_eq!(widget.reuse(Some("n")), None, "still hidden");
        assert_eq!(widget.close(), Some("b"));
        assert!(!widget.shown(number));
        assert_eq!(widget.reuse(Some("n")), None, "closing");
    }

    #[test]
    fn late_events_of_a_closed_widget_leave_the_next_one_alone() {
        let (mut widget, old) = on_screen("a", None);
        widget.focus(old, false);
        assert_eq!(widget.close(), Some("a"));
        let new = widget.begin(Some("n"));
        assert!(widget.built(new, &"b") && widget.shown(new));

        widget.focus(old, true);
        assert_eq!(widget.settle(old), None);
        assert_eq!(widget.close_number(old), None);
        assert_eq!(widget.close_reminder("n"), Some("b"));
    }

    #[test]
    fn an_answered_reminder_closes_only_a_widget_nobody_uses() {
        let (mut widget, _) = on_screen("a", Some("n"));
        assert_eq!(widget.close_reminder("other"), None);
        assert_eq!(widget.close_reminder("n"), Some("a"));

        // The user focused it first.
        let (mut widget, number) = on_screen("a", Some("n"));
        widget.focus(number, true);
        assert_eq!(widget.close_reminder("n"), None);

        // The user asked for it while it was being built, before any focus event.
        let mut widget = Widget::default();
        let number = widget.begin(Some("n"));
        widget.claim();
        assert_eq!(widget.close_reminder("n"), None);
        assert!(widget.built(number, &"a") && widget.shown(number));
    }

    #[test]
    fn a_reminder_keeps_a_widget_that_was_about_to_close() {
        let (mut widget, number) = on_screen("a", None);
        widget.focus(number, false);
        assert_eq!(widget.reuse(Some("n")), Some("a"));
        assert_eq!(widget.settle(number), None);
        assert_eq!(widget.close_reminder("n"), Some("a"));

        // One the user is typing in is not the reminder's to close.
        let (mut widget, _) = on_screen("a", None);
        assert_eq!(widget.reuse(Some("n")), Some("a"));
        assert_eq!(widget.close_reminder("n"), None);
    }
}
