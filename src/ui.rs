//! Нативный интерфейс «Дел» на AppKit через objc2: окно, поле ввода,
//! сегментированный фильтр, чекбокс звука, меню и собственный список задач
//! (NSView с отрисовкой через NSBezierPath / NSString). Без WebView и HTML.

use crate::logic::{App, Data, Filter, ProjectAdd};
use crate::sound::{self, SoundEvent};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;

use std::cell::RefCell;

// ─────────────────────────── Палитра ───────────────────────────

const BG: (f64, f64, f64) = (0.957, 0.965, 0.980);
const ACCENT: (f64, f64, f64) = (0.239, 0.415, 0.988);
const ACCENT_DARK: (f64, f64, f64) = (0.169, 0.322, 0.847);
const INK: (f64, f64, f64) = (0.102, 0.137, 0.212);
const MUTED: (f64, f64, f64) = (0.447, 0.494, 0.580);
const FAINT: (f64, f64, f64) = (0.627, 0.667, 0.741);
const CARD_BORDER: (f64, f64, f64) = (0.898, 0.914, 0.945);
const ADD_BORDER: (f64, f64, f64) = (0.871, 0.898, 0.937);
const CHIP_BG: (f64, f64, f64) = (0.937, 0.953, 0.992);
const CHIP_INK: (f64, f64, f64) = (0.357, 0.427, 0.561);
const DONE_INK: (f64, f64, f64) = (0.604, 0.643, 0.710);
const TRASH: (f64, f64, f64) = (0.706, 0.741, 0.796);

const PROJECT_COLORS: [(f64, f64, f64); 7] = [
    (0.580, 0.620, 0.690), // «Без проекта» — серый
    (0.239, 0.415, 0.988), // синий
    (0.545, 0.361, 0.965), // фиолетовый
    (0.078, 0.722, 0.651), // бирюзовый
    (0.925, 0.282, 0.600), // розовый
    (0.961, 0.620, 0.043), // янтарный
    (0.133, 0.773, 0.369), // зелёный
];

// ─────────────────────────── Геометрия ───────────────────────────

const LIST_INSET: f64 = 16.0;
const HEADER_H: f64 = 30.0;
const ROW_H: f64 = 52.0;
const ROW_GAP: f64 = 8.0;
const GROUP_GAP: f64 = 10.0;
const ADD_BAR_Y: f64 = 92.0;
const ADD_BAR_H: f64 = 48.0;
const FILTER_Y: f64 = 152.0;
const LIST_TOP: f64 = 194.0;

// ─────────────────────────── Глобальное состояние ───────────────────────────

struct Ui {
    app: App,
    filter: Filter,
    mtm: MainThreadMarker,
    window: Retained<NSWindow>,
    root: Retained<RootView>,
    field: Retained<NSTextField>,
    add_button: Retained<NSButton>,
    segmented: Retained<NSSegmentedControl>,
    sound_checkbox: Retained<NSButton>,
    new_project_button: Retained<NSButton>,
    scroll: Retained<NSScrollView>,
    list: Retained<TaskListView>,
    sounds: Vec<(SoundEvent, Retained<NSSound>)>,
    pending_project_task: Option<String>,
    _delegate: Retained<AppDelegate>,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let ui = borrow.as_mut().expect("UI не инициализирован");
        f(ui)
    })
}

fn try_with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|cell| {
        let mut borrow = cell.try_borrow_mut().ok()?;
        let ui = borrow.as_mut()?;
        Some(f(ui))
    })
}

// ─────────────────────────── Objective-C классы ───────────────────────────

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DelaAppDelegate"]
    struct AppDelegate;

    impl AppDelegate {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _sender: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSObjectProtocol for AppDelegate {}
    unsafe impl NSApplicationDelegate for AppDelegate {}
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DelaRootView"]
    struct RootView;

    impl RootView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            draw_root(self);
        }

        #[unsafe(method(resizeSubviewsWithOldSize:))]
        fn resize_subviews(&self, _old_size: NSSize) {
            try_with_ui(|ui| {
                layout_ui(ui);
                ui.root.setNeedsDisplay(true);
            });
        }

        // Enter в поле ввода
        #[unsafe(method(addTask:))]
        fn add_task(&self, _sender: &AnyObject) {
            add_task_impl();
        }

        #[unsafe(method(filterChanged:))]
        fn filter_changed(&self, _sender: &AnyObject) {
            with_ui(|ui| {
                let f = Filter::from_segment(ui.segmented.selectedSegment() as isize);
                ui.filter = f;
                render_ui(ui);
            });
        }

        #[unsafe(method(filterAll:))]
        fn filter_all(&self, _sender: &AnyObject) {
            set_filter_impl(Filter::All);
        }

        #[unsafe(method(filterActive:))]
        fn filter_active(&self, _sender: &AnyObject) {
            set_filter_impl(Filter::Active);
        }

        #[unsafe(method(filterDone:))]
        fn filter_done(&self, _sender: &AnyObject) {
            set_filter_impl(Filter::Done);
        }

        #[unsafe(method(focusField:))]
        fn focus_field(&self, _sender: &AnyObject) {
            with_ui(|ui| {
                let _ = ui.window.makeFirstResponder(Some(&*ui.field));
            });
        }

        #[unsafe(method(soundToggled:))]
        fn sound_toggled(&self, _sender: &AnyObject) {
            toggle_sound_impl();
        }

        #[unsafe(method(toggleSoundsMenu:))]
        fn toggle_sounds_menu(&self, _sender: &AnyObject) {
            toggle_sound_impl();
        }

        #[unsafe(method(newProject:))]
        fn new_project(&self, _sender: &AnyObject) {
            prompt_new_project(None);
        }

        #[unsafe(method(projectChosen:))]
        fn project_chosen(&self, sender: &AnyObject) {
            let item: &NSMenuItem = cast(sender);
            let tag = item.tag();
            if tag == -2 {
                let task_id = with_ui(|ui| ui.pending_project_task.clone());
                prompt_new_project(task_id);
                return;
            }
            with_ui(|ui| {
                let Some(tid) = ui.pending_project_task.clone() else {
                    return;
                };
                let pid: Option<String> = if tag >= 0 {
                    ui.app.data.projects.get(tag as usize).map(|p| p.id.clone())
                } else {
                    None
                };
                if ui.app.data.assign_task(&tid, pid.as_deref()) {
                    save_ui(ui);
                    render_ui(ui);
                }
            });
        }

        // Esc: очистить поле, если есть текст, иначе снять фокус
        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _sender: &AnyObject) {
            with_ui(|ui| {
                let value = ui.field.stringValue().to_string();
                if !value.trim().is_empty() {
                    ui.field.setStringValue(&NSString::from_str(""));
                } else {
                    let _ = ui.window.makeFirstResponder(None);
                }
            });
        }
    }

    unsafe impl NSObjectProtocol for RootView {}
);

impl RootView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(720.0, 764.0))]
        }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DelaTaskListView"]
    struct TaskListView;

    impl TaskListView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            draw_list(self);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            list_mouse_down(self, event);
        }
    }

    unsafe impl NSObjectProtocol for TaskListView {}
);

impl TaskListView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe {
            msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(700.0, 600.0))]
        }
    }
}

// ─────────────────────────── Вспомогательные функции ───────────────────────────

fn as_any<T>(obj: &T) -> &AnyObject {
    unsafe { &*(obj as *const T as *const AnyObject) }
}

fn cast<T>(obj: &AnyObject) -> &T {
    unsafe { &*(obj as *const AnyObject as *const T) }
}

fn col(rgb: (f64, f64, f64)) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(rgb.0, rgb.1, rgb.2, 1.0)
}

fn font(size: f64) -> Retained<NSFont> {
    NSFont::systemFontOfSize(size)
}

fn font_bold(size: f64) -> Retained<NSFont> {
    NSFont::boldSystemFontOfSize(size)
}

fn text_attrs(font: &NSFont, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    let font_key = unsafe { NSFontAttributeName };
    let color_key = unsafe { NSForegroundColorAttributeName };
    NSDictionary::from_slices(&[font_key, color_key], &[as_any(font), as_any(color)])
}

fn text_w(s: &str, f: &NSFont, color: &NSColor) -> f64 {
    let ns = NSString::from_str(s);
    let attrs = text_attrs(f, color);
    unsafe { ns.sizeWithAttributes(Some(&attrs)).width }
}

fn draw_text(s: &str, x: f64, y: f64, f: &NSFont, color: &NSColor) -> f64 {
    let ns = NSString::from_str(s);
    let attrs = text_attrs(f, color);
    let size = unsafe { ns.sizeWithAttributes(Some(&attrs)) };
    unsafe { ns.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attrs)) };
    size.width
}

fn truncate_text(s: &str, f: &NSFont, color: &NSColor, max_w: f64) -> String {
    if text_w(s, f, color) <= max_w {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate: String = chars.iter().collect::<String>() + "…";
        if text_w(&candidate, f, color) <= max_w {
            return candidate;
        }
    }
    "…".to_string()
}

fn fill_rounded(x: f64, y: f64, w: f64, h: f64, radius: f64, color: &NSColor) {
    color.setFill();
    let path = unsafe {
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)),
            radius,
            radius,
        )
    };
    path.fill();
}

fn stroke_rounded(x: f64, y: f64, w: f64, h: f64, radius: f64, color: &NSColor, line_w: f64) {
    color.setStroke();
    let path = unsafe {
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)),
            radius,
            radius,
        )
    };
    path.setLineWidth(line_w);
    path.stroke();
}

fn fill_circle(cx: f64, cy: f64, r: f64, color: &NSColor) {
    color.setFill();
    let rect = NSRect::new(NSPoint::new(cx - r, cy - r), NSSize::new(r * 2.0, r * 2.0));
    NSBezierPath::bezierPathWithOvalInRect(rect).fill();
}

fn stroke_circle(cx: f64, cy: f64, r: f64, color: &NSColor, line_w: f64) {
    color.setStroke();
    let rect = NSRect::new(NSPoint::new(cx - r, cy - r), NSSize::new(r * 2.0, r * 2.0));
    let path = NSBezierPath::bezierPathWithOvalInRect(rect);
    path.setLineWidth(line_w);
    path.stroke();
}

fn stroke_line(points: &[(f64, f64)], color: &NSColor, line_w: f64) {
    if points.len() < 2 {
        return;
    }
    color.setStroke();
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(NSPoint::new(points[0].0, points[0].1));
    for p in &points[1..] {
        path.lineToPoint(NSPoint::new(p.0, p.1));
    }
    path.setLineWidth(line_w);
    path.setLineCapStyle(NSLineCapStyle::Round);
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    path.stroke();
}

fn rect_contains(rect: NSRect, x: f64, y: f64, pad: f64) -> bool {
    x >= rect.origin.x - pad
        && x <= rect.origin.x + rect.size.width + pad
        && y >= rect.origin.y - pad
        && y <= rect.origin.y + rect.size.height + pad
}

fn plural_active(n: usize) -> &'static str {
    let n10 = n % 10;
    let n100 = n % 100;
    if n10 == 1 && n100 != 11 {
        "активная"
    } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
        "активные"
    } else {
        "активных"
    }
}

// ─────────────────────────── Логика интерфейса ───────────────────────────

fn save_ui(ui: &Ui) {
    if let Err(e) = ui.app.persist() {
        eprintln!("dela: не удалось сохранить данные: {e}");
    }
}

fn play_ui(ui: &Ui, event: SoundEvent) {
    if !sound::play_for(&ui.app.data, event) {
        return;
    }
    for (kind, snd) in &ui.sounds {
        if *kind == event {
            let _ = snd.stop();
            let _ = snd.play();
        }
    }
}

fn add_task_impl() {
    with_ui(|ui| {
        let raw = ui.field.stringValue().to_string();
        if ui.app.data.add_task(&raw).is_some() {
            ui.field.setStringValue(&NSString::from_str(""));
            save_ui(ui);
            play_ui(ui, SoundEvent::Added);
            render_ui(ui);
        } else if !raw.is_empty() {
            // строка из одних пробелов игнорируется и очищается
            ui.field.setStringValue(&NSString::from_str(""));
        }
        let _ = ui.window.makeFirstResponder(Some(&*ui.field));
    });
}

fn toggle_sound_impl() {
    with_ui(|ui| {
        ui.app.data.sound_enabled = !ui.app.data.sound_enabled;
        save_ui(ui);
        if ui.app.data.sound_enabled {
            // короткое подтверждение включения звука
            play_ui(ui, SoundEvent::Added);
        }
        render_ui(ui);
    });
}

fn set_filter_impl(f: Filter) {
    with_ui(|ui| {
        ui.filter = f;
        render_ui(ui);
    });
}

/// Диалог создания проекта. `assign_task` — если проект создаётся из чипа
/// задачи, новая группа сразу назначается этой задаче.
fn prompt_new_project(assign_task: Option<String>) {
    let Some((mtm, _window)) = try_with_ui(|ui| (ui.mtm, ui.window.clone())) else {
        return;
    };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("Новый проект"));
    alert.setInformativeText(&NSString::from_str(
        "Название станет заголовком группы задач. Пустые группы не показываются.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Создать"));
    alert.addButtonWithTitle(&NSString::from_str("Отмена"));
    let tf = NSTextField::new(mtm);
    tf.setFrame(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(260.0, 24.0),
    ));
    tf.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    tf.setPlaceholderString(Some(&NSString::from_str("Например, Работа")));
    tf.setStringValue(&NSString::from_str(""));
    tf.setBezeled(true);
    tf.setEditable(true);
    tf.setSelectable(true);
    alert.setAccessoryView(Some(&tf));
    let _ = alert.window().makeFirstResponder(Some(&*tf));
    let response = alert.runModal();
    if response != NSAlertFirstButtonReturn {
        return;
    }
    let name = tf.stringValue().to_string();
    with_ui(|ui| {
        match ui.app.data.add_project(&name) {
            ProjectAdd::Created(p) => {
                if let Some(tid) = assign_task {
                    ui.app.data.assign_task(&tid, Some(&p.id));
                }
                save_ui(ui);
                render_ui(ui);
            }
            ProjectAdd::Duplicate => {
                // Если проект уже есть — просто назначаем его задаче.
                if let Some(tid) = assign_task {
                    let key = name.trim().to_lowercase();
                    if let Some(existing) = ui
                        .app
                        .data
                        .projects
                        .iter()
                        .find(|p| p.name.to_lowercase() == key)
                        .cloned()
                    {
                        ui.app.data.assign_task(&tid, Some(&existing.id));
                        save_ui(ui);
                        render_ui(ui);
                    }
                }
            }
            ProjectAdd::Empty | ProjectAdd::TooLong => {}
        }
    });
}

// ─────────────────────────── Раскладка ───────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EmptyKind {
    NoTasks,
    NoActive,
    NoDone,
}

struct RowL {
    id: String,
    title: String,
    done: bool,
    row_x: f64,
    row_y: f64,
    row_w: f64,
    checkbox: NSRect,
    chip: NSRect,
    chip_label: String,
    delete: NSRect,
    title_x: f64,
    title_max_w: f64,
}

struct GroupL {
    title: String,
    color: usize,
    header_y: f64,
    rows: Vec<RowL>,
}

struct LayoutL {
    groups: Vec<GroupL>,
    height: f64,
    empty: Option<EmptyKind>,
}

fn compute_layout(data: &Data, filter: Filter, width: f64, min_height: f64) -> LayoutL {
    let chip_font = font(11.5);
    let chip_color = col(CHIP_INK);
    let mut groups: Vec<GroupL> = Vec::new();
    let mut y = 10.0;
    let row_x = LIST_INSET;
    let row_w = (width - 2.0 * LIST_INSET).max(160.0);
    for g in data.groups(filter) {
        let header_y = y;
        y += HEADER_H;
        let mut rows = Vec::new();
        for t in g.tasks {
            let label = match &t.project_id {
                Some(pid) => data
                    .project(pid)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Без проекта".to_string()),
                None => "Без проекта".to_string(),
            };
            let chip_w = (text_w(&label, &chip_font, &chip_color) + 32.0)
                .clamp(72.0, 170.0);
            let delete = NSRect::new(
                NSPoint::new(row_x + row_w - 42.0, y + 10.0),
                NSSize::new(32.0, 32.0),
            );
            let chip = NSRect::new(
                NSPoint::new(delete.origin.x - 8.0 - chip_w, y + 15.0),
                NSSize::new(chip_w, 22.0),
            );
            let checkbox = NSRect::new(
                NSPoint::new(row_x + 16.0, y + 15.0),
                NSSize::new(22.0, 22.0),
            );
            let title_x = checkbox.origin.x + 22.0 + 12.0;
            let title_max_w = (chip.origin.x - 12.0 - title_x).max(40.0);
            rows.push(RowL {
                id: t.id,
                title: t.title,
                done: t.done,
                row_x,
                row_y: y,
                row_w,
                checkbox,
                chip,
                chip_label: label,
                delete,
                title_x,
                title_max_w,
            });
            y += ROW_H + ROW_GAP;
        }
        y += GROUP_GAP;
        groups.push(GroupL {
            title: g.title,
            color: g.color,
            header_y,
            rows,
        });
    }
    let mut height = y + 4.0;
    let empty = if groups.is_empty() {
        height = min_height;
        Some(if data.total_count() == 0 {
            EmptyKind::NoTasks
        } else if filter == Filter::Active {
            EmptyKind::NoActive
        } else {
            EmptyKind::NoDone
        })
    } else {
        None
    };
    LayoutL {
        groups,
        height,
        empty,
    }
}

fn layout_ui(ui: &Ui) {
    let b = ui.root.bounds();
    let w = b.size.width;
    let h = b.size.height;

    let bar_x = 24.0;
    let bar_w = w - 48.0;
    let add_x = bar_x + bar_w - 14.0 - 30.0;
    let hint_x = add_x - 8.0 - 48.0;
    let field_x = bar_x + 16.0;
    let field_w = (hint_x - 8.0 - field_x).max(80.0);
    ui.field
        .setFrame(NSRect::new(NSPoint::new(field_x, 104.0), NSSize::new(field_w, 24.0)));
    ui.add_button
        .setFrame(NSRect::new(NSPoint::new(add_x, 101.0), NSSize::new(30.0, 30.0)));
    ui.sound_checkbox
        .setFrame(NSRect::new(NSPoint::new(w - 24.0 - 88.0, 22.0), NSSize::new(88.0, 24.0)));
    ui.segmented
        .setFrame(NSRect::new(NSPoint::new(24.0, FILTER_Y), NSSize::new(258.0, 28.0)));
    ui.new_project_button.setFrame(NSRect::new(
        NSPoint::new(w - 24.0 - 118.0, FILTER_Y - 1.0),
        NSSize::new(118.0, 30.0),
    ));
    ui.scroll.setFrame(NSRect::new(
        NSPoint::new(8.0, LIST_TOP),
        NSSize::new(w - 16.0, (h - LIST_TOP - 4.0).max(60.0)),
    ));

    let cs = ui.scroll.contentSize();
    let list_w = if cs.width > 0.0 { cs.width } else { w - 16.0 };
    let min_h = if cs.height > 0.0 { cs.height } else { 300.0 };
    let layout = compute_layout(&ui.app.data, ui.filter, list_w, min_h);
    let list_h = layout.height.max(min_h);
    ui.list
        .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(list_w, list_h)));
    ui.list.setNeedsDisplay(true);
}

fn render_ui(ui: &mut Ui) {
    ui.segmented.setSelectedSegment(ui.filter.segment());
    ui.sound_checkbox.setState(if ui.app.data.sound_enabled {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    layout_ui(ui);
    ui.root.setNeedsDisplay(true);
    ui.list.setNeedsDisplay(true);
    // после любого действия поле готово к вводу следующей задачи
    let _ = ui.window.makeFirstResponder(Some(&*ui.field));
}

// ─────────────────────────── Отрисовка: шапка и поле ввода ───────────────────────────

fn draw_root(view: &RootView) {
    UI.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(ui) = borrow.as_ref() else {
            return;
        };
        let b = view.bounds();
        let w = b.size.width;

        col(BG).setFill();
        NSBezierPath::bezierPathWithRect(b).fill();

        // Логотип: синяя плитка с галочкой
        let accent = col(ACCENT);
        fill_rounded(26.0, 16.0, 36.0, 36.0, 11.0, &accent);
        stroke_line(
            &[(36.5, 34.5), (42.5, 40.5), (52.0, 29.0)],
            &col((1.0, 1.0, 1.0)),
            3.2,
        );

        // Заголовок и счётчик
        draw_text("Дела", 75.0, 14.0, &font_bold(30.0), &col(INK));
        let subtitle = format!(
            "{} {} · {} всего",
            ui.app.data.active_count(),
            plural_active(ui.app.data.active_count()),
            ui.app.data.total_count()
        );
        draw_text(&subtitle, 76.0, 55.0, &font(12.5), &col(MUTED));

        // Поле добавления: белая карточка
        let bar_x = 24.0;
        let bar_w = w - 48.0;
        fill_rounded(bar_x, ADD_BAR_Y, bar_w, ADD_BAR_H, 14.0, &col((1.0, 1.0, 1.0)));
        stroke_rounded(
            bar_x + 0.5,
            ADD_BAR_Y + 0.5,
            bar_w - 1.0,
            ADD_BAR_H - 1.0,
            14.0,
            &col(ADD_BORDER),
            1.0,
        );
        // лёгкая акцентная черта слева внутри поля
        fill_rounded(bar_x + 12.0, ADD_BAR_Y + 16.0, 3.0, 16.0, 1.5, &col((0.62, 0.72, 0.99)));

        // Подсказка Enter в конце поля
        let add_x = bar_x + bar_w - 14.0 - 30.0;
        let hint_x = add_x - 8.0 - 48.0;
        fill_rounded(hint_x, ADD_BAR_Y + 13.0, 48.0, 22.0, 6.0, &col((0.937, 0.949, 0.973)));
        let hint_font = font(10.5);
        let hint_color = col(FAINT);
        let hw = text_w("Enter", &hint_font, &hint_color);
        draw_text(
            "Enter",
            hint_x + (48.0 - hw) / 2.0,
            ADD_BAR_Y + 17.5,
            &hint_font,
            &hint_color,
        );
    });
}

// ─────────────────────────── Отрисовка: список ───────────────────────────

fn draw_checkbox(rect: NSRect, done: bool) {
    let cx = rect.origin.x + rect.size.width / 2.0;
    let cy = rect.origin.y + rect.size.height / 2.0;
    if done {
        fill_circle(cx, cy, 11.0, &col(ACCENT));
        stroke_line(
            &[(cx - 5.0, cy + 0.3), (cx - 1.4, cy + 4.0), (cx + 5.4, cy - 3.8)],
            &col((1.0, 1.0, 1.0)),
            2.0,
        );
    } else {
        fill_circle(cx, cy, 11.0, &col((1.0, 1.0, 1.0)));
        stroke_circle(cx, cy, 10.2, &col((0.776, 0.808, 0.863)), 1.5);
    }
}

fn draw_trash(rect: NSRect) {
    let c = col(TRASH);
    let cx = rect.origin.x + rect.size.width / 2.0;
    let cy = rect.origin.y + rect.size.height / 2.0;
    // крышка и ручка
    stroke_line(&[(cx - 6.0, cy - 4.5), (cx + 6.0, cy - 4.5)], &c, 1.6);
    stroke_line(&[(cx - 2.6, cy - 7.2), (cx + 2.6, cy - 7.2)], &c, 1.6);
    stroke_line(&[(cx - 2.6, cy - 7.2), (cx - 2.6, cy - 4.5)], &c, 1.6);
    stroke_line(&[(cx + 2.6, cy - 7.2), (cx + 2.6, cy - 4.5)], &c, 1.6);
    // корпус
    stroke_rounded(cx - 4.6, cy - 3.0, 9.2, 10.2, 2.4, &c, 1.6);
    stroke_line(&[(cx - 1.6, cy + 0.2), (cx - 1.6, cy + 4.6)], &c, 1.4);
    stroke_line(&[(cx + 1.6, cy + 0.2), (cx + 1.6, cy + 4.6)], &c, 1.4);
}

fn draw_row(r: &RowL) {
    let card = if r.done {
        col((0.992, 0.995, 1.0))
    } else {
        col((1.0, 1.0, 1.0))
    };
    fill_rounded(r.row_x, r.row_y, r.row_w, ROW_H, 12.0, &card);
    let border = if r.done {
        col((0.933, 0.945, 0.965))
    } else {
        col(CARD_BORDER)
    };
    stroke_rounded(
        r.row_x + 0.5,
        r.row_y + 0.5,
        r.row_w - 1.0,
        ROW_H - 1.0,
        12.0,
        &border,
        1.0,
    );

    draw_checkbox(r.checkbox, r.done);

    // Заголовок
    let title_font = font(15.0);
    let title_color = col(if r.done { DONE_INK } else { INK });
    let title = truncate_text(&r.title, &title_font, &title_color, r.title_max_w);
    draw_text(&title, r.title_x, r.row_y + 15.0, &title_font, &title_color);
    if r.done {
        let tw = text_w(&title, &title_font, &title_color);
        stroke_line(
            &[
                (r.title_x, r.row_y + 24.6),
                (r.title_x + tw, r.row_y + 24.6),
            ],
            &col((0.70, 0.74, 0.80)),
            1.1,
        );
    }

    // Чип проекта (клик открывает меню назначения)
    fill_rounded(
        r.chip.origin.x,
        r.chip.origin.y,
        r.chip.size.width,
        r.chip.size.height,
        7.0,
        &col(CHIP_BG),
    );
    let chip_font = font(11.5);
    let chip_color = col(CHIP_INK);
    let chip_text = truncate_text(&r.chip_label, &chip_font, &chip_color, r.chip.size.width - 30.0);
    draw_text(
        &chip_text,
        r.chip.origin.x + 9.0,
        r.chip.origin.y + 4.5,
        &chip_font,
        &chip_color,
    );
    let chev_x = r.chip.origin.x + r.chip.size.width - 14.0;
    let chev_y = r.chip.origin.y + 8.5;
    stroke_line(
        &[(chev_x, chev_y), (chev_x + 3.5, chev_y + 3.5), (chev_x + 7.0, chev_y)],
        &chip_color,
        1.5,
    );

    draw_trash(r.delete);
}

fn draw_empty(view: &TaskListView, bounds: NSRect, kind: EmptyKind) {
    let cx = bounds.size.width / 2.0;
    let cy = bounds.size.height / 2.0;
    let (title, lines): (&str, [&str; 3]) = match kind {
        EmptyKind::NoTasks => (
            "Пока ни одной задачи",
            [
                "Добавьте первую задачу в поле выше —",
                "нажмите Enter, и она появится здесь.",
                "Проекты создаются кнопкой «+ Проект».",
            ],
        ),
        EmptyKind::NoActive => (
            "Все задачи выполнены",
            [
                "Отличная работа! Отмеченные задачи",
                "остались в разделе «Выполненные».",
                "Вернуть задачу в активные можно галочкой.",
            ],
        ),
        EmptyKind::NoDone => (
            "Выполненных пока нет",
            [
                "Отметьте задачу галочкой слева —",
                "она останется в списке, и её можно вернуть.",
                "",
            ],
        ),
    };

    let icon_cy = cy - 64.0;
    fill_circle(cx, icon_cy, 38.0, &col((0.918, 0.941, 0.992)));
    fill_rounded(cx - 17.0, icon_cy - 22.0, 34.0, 42.0, 9.0, &col((1.0, 1.0, 1.0)));
    stroke_rounded(
        cx - 16.5,
        icon_cy - 21.5,
        33.0,
        41.0,
        9.0,
        &col((0.871, 0.902, 0.969)),
        1.0,
    );
    draw_checkbox(
        NSRect::new(NSPoint::new(cx - 11.0, icon_cy - 12.0), NSSize::new(22.0, 22.0)),
        true,
    );
    stroke_line(
        &[(cx - 10.0, icon_cy + 7.5), (cx + 10.0, icon_cy + 7.5)],
        &col((0.83, 0.87, 0.94)),
        2.0,
    );

    let tf = font_bold(17.0);
    let tc = col(INK);
    let tw = text_w(title, &tf, &tc);
    draw_text(title, cx - tw / 2.0, cy - 4.0, &tf, &tc);

    let lf = font(13.0);
    let lc = col(MUTED);
    let mut y = cy + 28.0;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let lw = text_w(line, &lf, &lc);
        draw_text(line, cx - lw / 2.0, y, &lf, &lc);
        y += 20.0;
    }
}

fn draw_list(view: &TaskListView) {
    UI.with(|cell| {
        let Ok(borrow) = cell.try_borrow() else {
            return;
        };
        let Some(ui) = borrow.as_ref() else {
            return;
        };
        let bounds = view.bounds();
        let layout = compute_layout(&ui.app.data, ui.filter, bounds.size.width, bounds.size.height);

        for g in &layout.groups {
            // Цветная точка проекта
            let pc = PROJECT_COLORS[g.color % PROJECT_COLORS.len()];
            fill_circle(LIST_INSET + 7.0, g.header_y + 13.5, 4.0, &col(pc));

            let hf = font_bold(11.5);
            let hc = col(MUTED);
            let header = truncate_text(&g.title, &hf, &hc, bounds.size.width - 2.0 * LIST_INSET - 60.0);
            draw_text(&header, LIST_INSET + 18.0, g.header_y + 5.0, &hf, &hc);

            let cf = font(11.0);
            let cc = col(FAINT);
            let count = g.rows.len().to_string();
            let cw = text_w(&count, &cf, &cc);
            draw_text(
                &count,
                bounds.size.width - LIST_INSET - cw - 4.0,
                g.header_y + 5.5,
                &cf,
                &cc,
            );

            for r in &g.rows {
                draw_row(r);
            }
        }

        if let Some(kind) = layout.empty {
            draw_empty(view, bounds, kind);
        }
    });
}

// ─────────────────────────── Мышь по списку ───────────────────────────

fn list_mouse_down(view: &TaskListView, event: &NSEvent) {
    let p = view.convertPoint_fromView(event.locationInWindow(), None);
    enum Hit {
        Toggle(String),
        Delete(String),
        Menu(String, f64, f64),
        None,
    }
    let hit = match try_with_ui(|ui| {
        let b = view.bounds();
        let layout = compute_layout(&ui.app.data, ui.filter, b.size.width, b.size.height);
        for g in &layout.groups {
            for r in &g.rows {
                if rect_contains(r.checkbox, p.x, p.y, 7.0) {
                    return Hit::Toggle(r.id.clone());
                }
                if rect_contains(r.delete, p.x, p.y, 4.0) {
                    return Hit::Delete(r.id.clone());
                }
                if rect_contains(r.chip, p.x, p.y, 3.0) {
                    return Hit::Menu(
                        r.id.clone(),
                        r.chip.origin.x,
                        r.chip.origin.y + r.chip.size.height + 4.0,
                    );
                }
            }
        }
        Hit::None
    }) {
        Some(h) => h,
        None => return,
    };

    match hit {
        Hit::Toggle(id) => {
            with_ui(|ui| {
                if let Some(done) = ui.app.data.toggle_task(&id) {
                    save_ui(ui);
                    play_ui(
                        ui,
                        if done {
                            SoundEvent::Completed
                        } else {
                            SoundEvent::Reactivated
                        },
                    );
                    render_ui(ui);
                }
            });
        }
        Hit::Delete(id) => {
            with_ui(|ui| {
                if ui.app.data.delete_task(&id).is_some() {
                    save_ui(ui);
                    play_ui(ui, SoundEvent::Deleted);
                    render_ui(ui);
                }
            });
        }
        Hit::Menu(id, x, y) => {
            let Some(menu) = build_project_menu(&id) else {
                return;
            };
            menu.popUpMenuPositioningItem_atLocation_inView(
                None,
                NSPoint::new(x, y),
                Some(view),
            );
        }
        Hit::None => {}
    }
}

fn build_project_menu(task_id: &str) -> Option<Retained<NSMenu>> {
    let (mtm, root, current_project, projects) = try_with_ui(|ui| {
        ui.pending_project_task = Some(task_id.to_string());
        let current = ui
            .app
            .data
            .task(task_id)
            .and_then(|t| t.project_id.clone());
        let projects: Vec<(String, String)> = ui
            .app
            .data
            .projects
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        (ui.mtm, ui.root.clone(), current, projects)
    })?;

    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let target = as_any(&*root);

    let item = |title: &str, tag: isize, checked: bool| -> Retained<NSMenuItem> {
        let it = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(projectChosen:)),
                &NSString::from_str(""),
            )
        };
        it.setTag(tag);
        unsafe { it.setTarget(Some(target)) };
        it.setState(if checked {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        it
    };

    menu.addItem(&item(
        "Без проекта",
        -1,
        current_project.is_none(),
    ));
    for (i, (pid, name)) in projects.iter().enumerate() {
        menu.addItem(&item(
            &name,
            i as isize,
            current_project.as_deref() == Some(pid.as_str()),
        ));
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("＋ Новый проект…", -2, false));
    Some(menu)
}

// ─────────────────────────── Меню приложения ───────────────────────────

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
    target: Option<&AnyObject>,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    if let Some(t) = target {
        unsafe { item.setTarget(Some(t)) };
    }
    item
}

fn build_menu(ns_app: &NSApplication, root: &RootView, mtm: MainThreadMarker) {
    let main_menu = NSMenu::new(mtm);
    let root_any = as_any(root);

    // Меню приложения «Дела»
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&menu_item(
        mtm,
        "О приложении «Дела»",
        Some(sel!(orderFrontStandardAboutPanel:)),
        "",
        None,
    ));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&menu_item(mtm, "Скрыть «Дела»", Some(sel!(hide:)), "h", None));
    app_menu.addItem(&menu_item(mtm, "Скрыть остальные", Some(sel!(hideOtherApplications:)), "h", None));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&menu_item(mtm, "Завершить «Дела»", Some(sel!(terminate:)), "q", None));
    app_item.setSubmenu(Some(&app_menu));
    main_menu.addItem(&app_item);

    // Правка — стандартные команды для поля ввода
    let edit_item = NSMenuItem::new(mtm);
    let edit_menu = NSMenu::new(mtm);
    edit_menu.addItem(&menu_item(mtm, "Отменить", Some(sel!(undo:)), "z", None));
    edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
    edit_menu.addItem(&menu_item(mtm, "Вырезать", Some(sel!(cut:)), "x", None));
    edit_menu.addItem(&menu_item(mtm, "Копировать", Some(sel!(copy:)), "c", None));
    edit_menu.addItem(&menu_item(mtm, "Вставить", Some(sel!(paste:)), "v", None));
    edit_menu.addItem(&menu_item(mtm, "Выбрать всё", Some(sel!(selectAll:)), "a", None));
    edit_item.setSubmenu(Some(&edit_menu));
    main_menu.addItem(&edit_item);

    // Вид — фильтры ⌘1/2/3, звук, фокус на поле
    let view_item = NSMenuItem::new(mtm);
    let view_menu = NSMenu::new(mtm);
    view_menu.addItem(&menu_item(mtm, "Все", Some(sel!(filterAll:)), "1", Some(root_any)));
    view_menu.addItem(&menu_item(mtm, "Активные", Some(sel!(filterActive:)), "2", Some(root_any)));
    view_menu.addItem(&menu_item(mtm, "Выполненные", Some(sel!(filterDone:)), "3", Some(root_any)));
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
    view_menu.addItem(&menu_item(mtm, "Звуки операций", Some(sel!(toggleSoundsMenu:)), "s", Some(root_any)));
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
    view_menu.addItem(&menu_item(mtm, "Новая задача", Some(sel!(focusField:)), "n", Some(root_any)));
    view_item.setSubmenu(Some(&view_menu));
    main_menu.addItem(&view_item);

    ns_app.setMainMenu(Some(&main_menu));
}

// ─────────────────────────── Точка входа ───────────────────────────

pub fn run() {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("dela: интерфейс AppKit должен запускаться в главном потоке");
        return;
    };
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = AppDelegate::new(mtm);
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    let root = RootView::new(mtm);
    let field = NSTextField::new(mtm);
    field.setBezeled(false);
    field.setDrawsBackground(false);
    field.setEditable(true);
    field.setSelectable(true);
    field.setUsesSingleLineMode(true);
    field.setFocusRingType(NSFocusRingType::None);
    field.setFont(Some(&NSFont::systemFontOfSize(15.0)));
    field.setTextColor(Some(&col(INK)));
    field.setPlaceholderString(Some(&NSString::from_str(
        "Что нужно сделать?  Например, «Купить продукты»",
    )));
    field.setStringValue(&NSString::from_str(""));
    unsafe { field.setTarget(Some(as_any(&*root))) };
    unsafe { field.setAction(Some(sel!(addTask:))) };

    let add_button = NSButton::new(mtm);
    add_button.setButtonType(NSButtonType::MomentaryPushIn);
    add_button.setBezelStyle(NSBezelStyle::Circular);
    add_button.setTitle(&NSString::from_str("+"));
    add_button.setFont(Some(&NSFont::systemFontOfSize(19.0)));
    unsafe { add_button.setTarget(Some(as_any(&*root))) };
    unsafe { add_button.setAction(Some(sel!(addTask:))) };
    add_button.setBezelColor(Some(&col(ACCENT)));
    add_button.setContentTintColor(Some(&col((1.0, 1.0, 1.0))));
    add_button.setToolTip(Some(&NSString::from_str("Добавить задачу (Enter)")));

    let labels = NSArray::from_retained_slice(&[
        NSString::from_str("Все"),
        NSString::from_str("Активные"),
        NSString::from_str("Выполненные"),
    ]);
    let segmented = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &labels,
            NSSegmentSwitchTracking::SelectOne,
            Some(as_any(&*root)),
            Some(sel!(filterChanged:)),
            mtm,
        )
    };
    segmented.setSelectedSegment(0);
    segmented.setSegmentStyle(NSSegmentStyle::Rounded);
    segmented.setSelectedSegmentBezelColor(Some(&col(ACCENT)));

    let new_project_button = NSButton::new(mtm);
    new_project_button.setButtonType(NSButtonType::MomentaryPushIn);
    new_project_button.setBezelStyle(NSBezelStyle::Push);
    new_project_button.setTitle(&NSString::from_str("+ Проект"));
    new_project_button.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    unsafe { new_project_button.setTarget(Some(as_any(&*root))) };
    unsafe { new_project_button.setAction(Some(sel!(newProject:))) };
    new_project_button.setToolTip(Some(&NSString::from_str("Создать проект для группировки задач")));

    let sound_checkbox = NSButton::new(mtm);
    sound_checkbox.setButtonType(NSButtonType::Switch);
    sound_checkbox.setTitle(&NSString::from_str("Звуки"));
    sound_checkbox.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    unsafe { sound_checkbox.setTarget(Some(as_any(&*root))) };
    unsafe { sound_checkbox.setAction(Some(sel!(soundToggled:))) };
    sound_checkbox.setState(NSControlStateValueOn);
    sound_checkbox.setToolTip(Some(&NSString::from_str("Короткие звуки добавления, выполнения и удаления")));

    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setHasHorizontalScroller(false);
    scroll.setAutohidesScrollers(true);
    scroll.setBorderType(NSBorderType::NoBorder);
    scroll.setScrollerStyle(NSScrollerStyle::Overlay);
    let list = TaskListView::new(mtm);
    list.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
    scroll.setDocumentView(Some(&list));
    let clip = scroll.contentView();
    clip.setDrawsBackground(false);

    root.addSubview(&field);
    root.addSubview(&add_button);
    root.addSubview(&segmented);
    root.addSubview(&new_project_button);
    root.addSubview(&sound_checkbox);
    root.addSubview(&scroll);

    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let window: Retained<NSWindow> = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(720.0, 764.0)),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("Дела"));
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    window.setBackgroundColor(Some(&col(BG)));
    window.setContentMinSize(NSSize::new(420.0, 560.0));
    window.setContentView(Some(&root));
    window.center();

    // Звуки: WAV встроены в бинарник, офлайн, без внешних файлов.
    let mut sounds = Vec::new();
    for event in SoundEvent::ALL {
        let (_name, bytes) = event.asset();
        let data = unsafe {
            NSData::dataWithBytes_length(bytes.as_ptr() as *const std::ffi::c_void, bytes.len())
        };
        if let Some(snd) = unsafe { NSSound::initWithData(NSSound::alloc(), &data) } {
            snd.setVolume(0.55);
            sounds.push((event, snd));
        }
    }

    let app = App::open_default();

    UI.with(|cell| {
        *cell.borrow_mut() = Some(Ui {
            app,
            filter: Filter::All,
            mtm,
            window: window.clone(),
            root: root.clone(),
            field,
            add_button,
            segmented,
            sound_checkbox,
            new_project_button,
            scroll,
            list,
            sounds,
            pending_project_task: None,
            _delegate: delegate,
        });
    });

    build_menu(&ns_app, &root, mtm);

    with_ui(|ui| {
        render_ui(ui);
        let _ = ui.window.makeFirstResponder(Some(&*ui.field));
    });

    unsafe { window.makeKeyAndOrderFront(None) };
    ns_app.activateIgnoringOtherApps(true);
    ns_app.run();
}
