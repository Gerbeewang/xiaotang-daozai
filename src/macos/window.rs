//! macOS 的窗口层：屏幕枚举、岛体定位、鼠标穿透与前台窗口检测。
//!
//! 与 Windows 的 `native.rs` 对应。坐标一律用「左上角为原点、逻辑点」的屏幕坐标系，
//! 与 egui 的 `monitor_position` / `OuterPosition` 一致。

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::msg_send_id;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWindowLevel, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSSize, NSString};

use crate::display_layout::{Bounds, Display};
use crate::model::Dock;

/// 浮在普通窗口与浮动面板之上、但仍在菜单栏之下的窗口层级。
const ISLAND_LEVEL: NSWindowLevel = 6;

/// 菜单栏所在的窗口层级；高于它的窗口才能压在菜单栏上。
const MENU_BAR_LEVEL: NSWindowLevel = 24;

/// 岛体窗口是否允许成为焦点窗口。需要输入时才打开，避免抢走其他应用的输入。
static KEY_CAPABLE: AtomicBool = AtomicBool::new(false);

/// 主线程标记；窗口层只在主线程（eframe 的 update）里调用。
fn mtm() -> MainThreadMarker {
    // SAFETY: 调用方都在 eframe 的主线程里（`Shell::new` / `Shell::update`）。
    unsafe { MainThreadMarker::new_unchecked() }
}

/// 主屏（带菜单栏的那块，AppKit 坐标系以它的左下角为原点）的高度，
/// 用来把 AppKit 的左下角原点翻转成左上角原点。
///
/// 不能用 `NSScreen::mainScreen`：它返回键盘焦点所在的屏幕，多屏且分辨率不同时高度会变。
fn main_screen_height() -> f64 {
    let screens = NSScreen::screens(mtm());
    screens.iter().next().map(|screen| screen.frame().size.height).unwrap_or(0.0)
}

// ---------------------------------------------------------------- 屏幕

/// 接入的显示器。`id` 用屏幕在系统里的固定序号，重排后仍能对上。
pub fn connected() -> Vec<Display> {
    let mtm = mtm();
    let screens = NSScreen::screens(mtm);
    let main_height = main_screen_height();
    let mut displays = Vec::new();
    for (index, screen) in screens.iter().enumerate() {
        let frame = screen.frame();
        let visible = screen.visibleFrame();
        // AppKit 的 y 从屏幕底部往上；这里统一换成左上角原点。
        let top = main_height - frame.origin.y - frame.size.height;
        let visible_top = main_height - visible.origin.y - visible.size.height;
        let bounds = Bounds {
            left: frame.origin.x.round() as i32,
            top: top.round() as i32,
            right: (frame.origin.x + frame.size.width).round() as i32,
            bottom: (top + frame.size.height).round() as i32,
        };
        // 工作区顶边是菜单栏下沿：开启「避开顶栏」时岛落在菜单栏下方。
        let work = Bounds {
            left: visible.origin.x.round() as i32,
            top: visible_top.round() as i32,
            right: (visible.origin.x + visible.size.width).round() as i32,
            bottom: (visible_top + visible.size.height).round() as i32,
        };
        // 屏幕列表的第一块带菜单栏，即主屏。
        let primary = index == 0;
        // SAFETY: 只读取屏幕的显示名称与最高刷新率。
        let (name, refresh) = unsafe {
            (screen.localizedName(), screen.maximumFramesPerSecond())
        };
        displays.push(Display {
            id: format!("macos-screen-{index}"),
            label: name.to_string(),
            bounds,
            work,
            auto_bottom: 0,
            primary,
            // 屏幕和光标已是逻辑点。Retina 像素倍率由 winit 应用，拖动位置时不能再除一次。
            dpi: 96,
            refresh_millihertz: if refresh > 0 { (refresh as u32).saturating_mul(1000) } else { 0 },
        });
    }
    displays
}

// ---------------------------------------------------------------- 焦点窗口

thread_local! {
    /// 岛体窗口；方法覆盖里用它的指针区分岛体窗口和设置窗口。
    static ISLAND_WINDOW: std::cell::RefCell<Option<Retained<NSWindow>>> = const { std::cell::RefCell::new(None) };
}

/// 让岛体窗口只有在「需要输入」时才允许成为焦点窗口。
///
/// winit 的窗口类把 `canBecomeKeyWindow` 固定写成 true，无边框的岛体窗口会抢走其他应用的键盘输入。
/// 这里替换该类上的这两个方法：岛体窗口返回 `KEY_CAPABLE`，其余窗口（设置窗口）仍返回 true。
///
/// 不能给岛体窗口换一个窗口类：winit 用 KVO 观察窗口属性，换类会让观察失效并在回调里 panic。
/// 替换方法则没有这个问题，KVO 子类从原类继承新实现。
fn install_key_capable_override(window: &NSWindow) {
    use std::ffi::CString;
    use std::sync::OnceLock;

    unsafe extern "C" fn can_become_key(this: *mut AnyObject, _cmd: Sel) -> bool {
        let island = ISLAND_WINDOW.with(|slot| slot.borrow().as_ref().map(|window| Retained::as_ptr(window) as usize));
        if island == Some(this as usize) {
            KEY_CAPABLE.load(Ordering::Relaxed)
        } else {
            true
        }
    }

    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let class = window.class();
        let Ok(name) = CString::new(class.name()) else { return };
        // SAFETY: 类名以 NUL 结尾；替换的是该类上已有的两个无参方法，返回 BOOL，
        // 与 AppKit 的声明一致。只替换实现，不新增实例变量，也不改动类的继承关系。
        unsafe {
            let class = objc2::ffi::objc_getClass(name.as_ptr());
            if class.is_null() {
                return;
            }
            let types = c"c@:";
            let imp: unsafe extern "C" fn(*mut AnyObject, Sel) -> bool = can_become_key;
            let imp = std::mem::transmute::<
                unsafe extern "C" fn(*mut AnyObject, Sel) -> bool,
                unsafe extern "C" fn(),
            >(imp);
            for selector in [c"canBecomeKeyWindow", c"canBecomeMainWindow"] {
                let selector = objc2::ffi::sel_registerName(selector.as_ptr());
                objc2::ffi::class_replaceMethod(
                    class as *mut objc2::ffi::objc_class,
                    selector,
                    Some(imp),
                    types.as_ptr(),
                );
            }
        }
    });
}

// ---------------------------------------------------------------- 窗口

/// 岛体窗口：非激活、置顶、按需穿透鼠标。
pub struct Window {
    window: Retained<NSWindow>,
    /// 当前是否让鼠标事件穿透到下层窗口。
    passthrough: bool,
    /// 当前是否允许成为焦点窗口。
    key_capable: bool,
    /// 当前窗口层级是否已高于菜单栏。
    above_menu_bar: bool,
    /// 上一次定位用到的参数，避免每帧重复设置窗口位置。
    placed: Option<(i32, i32, i32, i32)>,
}

impl Window {
    /// 取到 eframe 创建的主窗口，并改成岛体需要的样式。
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = cc.window_handle().ok()?;
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else { return None };
        let view = appkit.ns_view.as_ptr() as *mut AnyObject;
        // SAFETY: `ns_view` 是 winit 窗口的内容视图；下面只读取它的 `window` 属性，
        // 并在整个 AppKit 调用期间保持窗口存活。
        unsafe {
            let window: Option<Retained<NSWindow>> = msg_send_id![view, window];
            let window = window?;
            ISLAND_WINDOW.with(|slot| *slot.borrow_mut() = Some(window.clone()));
            install_key_capable_override(&window);
            window.setLevel(ISLAND_LEVEL);
            window.setHasShadow(false);
            window.setOpaque(false);
            window.setIgnoresMouseEvents(true);
            // 出现在所有桌面、不参与窗口切换、不被全屏应用遮挡。
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::IgnoresCycle
                    | NSWindowCollectionBehavior::Stationary,
            );
            KEY_CAPABLE.store(false, Ordering::Relaxed);
            Some(Self { window, passthrough: true, key_capable: false, above_menu_bar: false, placed: None })
        }
    }

    /// 把窗口摆到目标屏幕。坐标是「左上角原点」的屏幕逻辑点，`scale` 是岛体大小的倍率。
    pub fn place(
        &mut self,
        bounds: Bounds,
        offset: f32,
        dock: Dock,
        horizontal_width: f32,
        scale: f32,
    ) -> bool {
        let horizontal_width = horizontal_width.max(crate::app::WIN_W);
        let canvas = if dock.is_side() {
            (crate::side_dock::SIDE_W, crate::side_dock::SIDE_H)
        } else {
            (horizontal_width + crate::app::CANVAS_W - crate::app::WIN_W, crate::app::WIN_H)
        };
        let origin = if dock.is_side() {
            crate::display_layout::side_origin(
                bounds,
                dock,
                canvas,
                crate::side_dock::SIDE_HALF_EXTENT,
                scale,
                offset,
            )
        } else {
            crate::display_layout::horizontal_origin_for_width(bounds, dock, scale, offset, horizontal_width)
        };
        let Some((x, y)) = origin else { return false };
        let (w, h) = ((canvas.0 * scale).round() as i32, (canvas.1 * scale).round() as i32);
        let (x, y, w, h) = (x, y, w.max(1), h.max(1));
        if self.placed != Some((x, y, w, h)) {
            let height = main_screen_height();
            // SAFETY: 窗口由 `self.window` 持有；这里只改窗口的几何。
            unsafe {
                self.window.setContentSize(NSSize::new(f64::from(w), f64::from(h)));
                // AppKit 的原点在左下角：窗口底边 y = 屏幕高 - 顶边 y - 窗口高。
                self.window.setFrameOrigin(NSPoint::new(f64::from(x), height - f64::from(y + h)));
            }
            self.placed = Some((x, y, w, h));
        }
        true
    }

    /// 设置岛是否压在菜单栏之上。
    ///
    /// AppKit 默认把窗口约束在屏幕的可见区域内（菜单栏下方）；只有层级高于菜单栏的窗口才能停在屏幕顶边。
    pub fn set_above_menu_bar(&mut self, above: bool) {
        if self.above_menu_bar != above {
            self.above_menu_bar = above;
            self.window.setLevel(if above { MENU_BAR_LEVEL + 1 } else { ISLAND_LEVEL });
        }
    }

    /// 窗口左上角在屏幕上的位置（逻辑点，左上角原点）。
    pub fn origin(&self) -> Option<(f64, f64)> {
        let frame = self.window.frame();
        let height = main_screen_height();
        Some((frame.origin.x, height - frame.origin.y - frame.size.height))
    }

    /// 当前是否让鼠标穿透到下层窗口。
    pub fn is_passthrough(&self) -> bool {
        self.passthrough
    }

    /// 设置鼠标是否穿透到下层窗口。
    pub fn set_passthrough(&mut self, passthrough: bool) {
        if self.passthrough != passthrough {
            self.passthrough = passthrough;
            self.window.setIgnoresMouseEvents(passthrough);
        }
    }

    /// 需要键盘输入时让窗口可以成为焦点窗口。
    pub fn set_key_capable(&mut self, capable: bool) {
        if self.key_capable != capable {
            self.key_capable = capable;
            KEY_CAPABLE.store(capable, Ordering::Relaxed);
        }
    }

    /// 把岛体窗口带到前台并取得键盘焦点。
    pub fn focus(&self) {
        KEY_CAPABLE.store(true, Ordering::Relaxed);
        // SAFETY: 激活应用并把窗口带到前台；窗口由 `self.window` 持有。
        unsafe {
            NSApplication::sharedApplication(mtm()).activate();
            self.window.makeKeyAndOrderFront(None);
        }
    }

    /// 交出键盘焦点，让其他应用恢复输入。
    pub fn resign_key(&self) {
        KEY_CAPABLE.store(false, Ordering::Relaxed);
        // SAFETY: 只让窗口放弃焦点状态。
        unsafe { self.window.resignKeyWindow() };
    }

    /// 显示或隐藏窗口。
    pub fn set_visible(&self, visible: bool) {
        if self.window.isVisible() == visible {
            return;
        }
        if visible {
            // SAFETY: 把窗口提到前台显示，不改变焦点状态。
            unsafe { self.window.orderFrontRegardless() };
        } else {
            // SAFETY: 隐藏窗口。
            unsafe { self.window.orderOut(None) };
        }
    }
}

// ---------------------------------------------------------------- 光标

/// 鼠标在屏幕上的位置（逻辑点，左上角原点）。
pub fn cursor_position() -> Option<(f64, f64)> {
    // SAFETY: `mouseLocation` 是类方法，不涉及对象生命周期。
    let point = unsafe { NSEvent::mouseLocation() };
    Some((point.x, main_screen_height() - point.y))
}

/// 鼠标左键当前是否按着。
pub fn primary_button_down() -> bool {
    // SAFETY: `pressedMouseButtons` 是类方法，返回按下的按钮位掩码。
    unsafe { NSEvent::pressedMouseButtons() & 1 != 0 }
}

// ---------------------------------------------------------------- 前台窗口

/// 前台应用的全屏窗口；用来让岛在全屏时让开。
pub struct Fullscreen {
    pub monitor: Bounds,
    /// macOS 没有游戏防误触的概念，恒为 false。
    pub game: bool,
}

struct WindowInfo {
    owner: i64,
    layer: i64,
    bounds: (f64, f64, f64, f64),
}

/// 读当前屏幕上所有窗口的归属、层级与范围（CoreGraphics 的坐标系是左上角原点）。
fn window_infos() -> Vec<WindowInfo> {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_graphics::geometry::CGRect;
    use core_graphics::window::{
        copy_window_info, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
        kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
    };

    let option = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let Some(list) = copy_window_info(option, 0) else { return Vec::new() };
    let mut out = Vec::new();
    for item in list.iter() {
        // SAFETY: 窗口列表里的每一项都是 CFDictionary；下面只按键取值，不改动它们。
        let dict: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(*item as *const _) };
        let number = |key: *const _| -> Option<i64> {
            let key = unsafe { CFString::wrap_under_get_rule(key as *const _) };
            let value = dict.find(&key)?;
            let number = unsafe { CFNumber::wrap_under_get_rule(value.as_CFTypeRef() as *const _) };
            number.to_i64()
        };
        let Some(owner) = number(unsafe { kCGWindowOwnerPID }) else { continue };
        let layer = number(unsafe { kCGWindowLayer }).unwrap_or(-1);
        let key = unsafe { CFString::wrap_under_get_rule(kCGWindowBounds as *const _) };
        let Some(value) = dict.find(&key) else { continue };
        // `kCGWindowBounds` 的值是一份描述矩形的字典，用系统函数还原成 CGRect。
        let raw = value.as_CFTypeRef() as *const _;
        let rect_dict = unsafe { CFDictionary::wrap_under_get_rule(raw) };
        let Some(rect) = CGRect::from_dict_representation(&rect_dict) else { continue };
        let (x, y) = (rect.origin.x, rect.origin.y);
        let (w, h) = (rect.size.width, rect.size.height);
        out.push(WindowInfo { owner, layer, bounds: (x, y, w, h) });
    }
    out
}

/// 窗口是否盖满整块屏幕（留 2 点容差）。
fn covers(rect: (f64, f64, f64, f64), bounds: Bounds) -> bool {
    let tolerance = 2.0;
    let (x, y, w, h) = rect;
    (x - f64::from(bounds.left)).abs() <= tolerance
        && (y - f64::from(bounds.top)).abs() <= tolerance
        && (w - f64::from(bounds.right - bounds.left)).abs() <= tolerance
        && (h - f64::from(bounds.bottom - bounds.top)).abs() <= tolerance
}

/// 前台应用是否有窗口盖满 `island` 所在的屏幕。
pub fn fullscreen_on(island: Bounds) -> Option<Fullscreen> {
    // SAFETY: 只读取前台应用的进程号。
    let front = unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }?;
    let pid = i64::from(unsafe { front.processIdentifier() });
    let own = i64::from(std::process::id());
    let found = window_infos().into_iter().any(|window| {
        window.owner != own && window.owner == pid && window.layer == 0 && covers(window.bounds, island)
    });
    found.then_some(Fullscreen { monitor: island, game: false })
}

/// 仅激活持有相同数据目录的实例，避免把当前进程或隔离的测试实例带到前台。
pub fn activate_existing(pid: libc::pid_t) -> bool {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    if pid <= 0 || pid == std::process::id() as libc::pid_t { return false; }
    let bundle = NSString::from_str("com.renly.daozai");
    // SAFETY: 主线程按包标识和锁文件记录的 PID 选择目标应用。
    let apps = unsafe { NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle) };
    apps.iter().any(|app| unsafe {
        app.processIdentifier() == pid && app.activateWithOptions(NSApplicationActivationOptions::empty())
    })
}

/// 岛体窗口；拖出需要从它的内容视图发起拖拽会话。
pub fn island_window() -> Option<Retained<NSWindow>> {
    ISLAND_WINDOW.with(|slot| slot.borrow().clone())
}

/// 当前的前台应用名。
pub fn frontmost_app_name() -> Option<String> {
    // SAFETY: 只读取前台应用的名称。
    let front = unsafe { NSWorkspace::sharedWorkspace().frontmostApplication() }?;
    unsafe { front.localizedName() }.map(|name| name.to_string())
}

// ---------------------------------------------------------------- 应用形态

/// 把应用设成「不在 Dock 显示、不抢菜单栏」的附件形态。
pub fn set_accessory() {
    let _ = NSApplication::sharedApplication(mtm())
        .setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

/// 应用当前是否处于前台。
pub fn app_active() -> bool {
    // SAFETY: 只读取应用的激活状态。
    unsafe { NSApplication::sharedApplication(mtm()).isActive() }
}

/// 取出窗口的类名，用于确认拿到的是 winit 的窗口而不是别的东西。
#[allow(dead_code)]
pub fn window_class_name(window: &NSWindow) -> String {
    window.class().name().to_string()
}

/// 让 egui 的主窗口坐标与 AppKit 坐标保持一致时用到的屏幕原点。
#[allow(dead_code)]
pub fn egui_monitor_origin() -> Option<egui::Pos2> {
    let screen = NSScreen::mainScreen(mtm())?;
    let frame = screen.frame();
    let height = main_screen_height();
    Some(egui::pos2(
        frame.origin.x as f32,
        (height - frame.origin.y - frame.size.height) as f32,
    ))
}
