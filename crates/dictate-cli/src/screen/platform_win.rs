// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationLegacyIAccessiblePattern,
    IUIAutomationScrollItemPattern, IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTextPattern, IUIAutomationTogglePattern, IUIAutomationTreeWalker,
    IUIAutomationValuePattern, ScrollAmount_LargeIncrement, ScrollAmount_NoAmount,
    ScrollAmount_SmallIncrement, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_ExpandCollapsePatternId, UIA_HyperlinkControlTypeId, UIA_InvokePatternId,
    UIA_LegacyIAccessiblePatternId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId, UIA_PaneControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_ScrollItemPatternId, UIA_ScrollPatternId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId, UIA_TableControlTypeId, UIA_TextControlTypeId, UIA_TextPatternId,
    UIA_TogglePatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_CONTROLTYPE_ID,
};

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> *mut core::ffi::c_void;
    fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process: *mut u32) -> u32;
    fn GetWindow(window: *mut core::ffi::c_void, command: u32) -> *mut core::ffi::c_void;
    fn GetWindowLongW(window: *mut core::ffi::c_void, index: i32) -> i32;
    fn EnumWindows(
        callback: unsafe extern "system" fn(*mut core::ffi::c_void, isize) -> i32,
        param: isize,
    ) -> i32;
    fn GetWindowRect(window: *mut core::ffi::c_void, rect: *mut NativeRect) -> i32;
    fn IsWindowVisible(window: *mut core::ffi::c_void) -> i32;
    fn GetAncestor(window: *mut core::ffi::c_void, flags: u32) -> *mut core::ffi::c_void;
    fn GetWindowTextLengthW(window: *mut core::ffi::c_void) -> i32;
    fn GetWindowTextW(window: *mut core::ffi::c_void, buffer: *mut u16, capacity: i32) -> i32;
}

#[repr(C)]
struct NativeRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const GWL_EXSTYLE: i32 = -20;
const WS_EX_TRANSPARENT: u32 = 0x20;
const GA_ROOT: u32 = 2;

struct BlockCtx {
    target: *mut core::ffi::c_void,
    target_process: u32,
    windows: Vec<(bool, super::Rect, String)>,
}

unsafe extern "system" fn block_visit(hwnd: *mut core::ffi::c_void, param: isize) -> i32 {
    let ctx = unsafe { &mut *(param as *mut BlockCtx) };
    if hwnd == ctx.target {
        return 0;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut process);
    }
    if process == ctx.target_process || crate::insert::own_process(process) {
        return 1;
    }
    let mut rect = NativeRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return 1;
    }
    let area = super::Rect {
        x: rect.left,
        y: rect.top,
        width: rect.right.saturating_sub(rect.left),
        height: rect.bottom.saturating_sub(rect.top),
    };
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    let mut title = String::new();
    if length > 0 {
        let mut buffer = vec![0u16; (length as usize + 1).min(512)];
        let written = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
        if written > 0 {
            title = String::from_utf16_lossy(&buffer[..written as usize]);
        }
    }
    let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    ctx.windows
        .push((style & WS_EX_TRANSPARENT != 0, area, title));
    1
}

fn covering_window(window: usize, area: super::Rect) -> Option<String> {
    if area.width <= 0 || area.height <= 0 {
        return None;
    }
    unsafe {
        let raw = window as *mut core::ffi::c_void;
        let found = GetAncestor(raw, GA_ROOT);
        let target = if found.is_null() { raw } else { found };
        let mut process = 0u32;
        GetWindowThreadProcessId(target, &mut process);
        let mut ctx = BlockCtx {
            target,
            target_process: process,
            windows: Vec::new(),
        };
        EnumWindows(block_visit, std::ptr::from_mut(&mut ctx) as isize);
        let borrowed: Vec<(bool, super::Rect, &str)> = ctx
            .windows
            .iter()
            .map(|(transparent, rect, title)| (*transparent, *rect, title.as_str()))
            .collect();
        super::click_blocked(area, &borrowed)
    }
}

pub(super) fn front(window: usize) -> bool {
    unsafe {
        let target = window as *mut core::ffi::c_void;
        let foreground = GetForegroundWindow();
        if foreground == target {
            return true;
        }
        if foreground.is_null() {
            return false;
        }
        let mut front_process = 0u32;
        let mut target_process = 0u32;
        GetWindowThreadProcessId(foreground, &mut front_process);
        GetWindowThreadProcessId(target, &mut target_process);
        if front_process == 0 || front_process != target_process {
            return false;
        }
        const GWL_STYLE: i32 = -16;
        const WS_CAPTION: u32 = 0x00C0_0000;
        const GW_OWNER: u32 = 4;
        if (GetWindowLongW(foreground, GWL_STYLE) as u32) & WS_CAPTION != 0 {
            return false;
        }
        let mut current = foreground;
        for _ in 0..8 {
            let owner = GetWindow(current, GW_OWNER);
            if owner.is_null() || owner == current {
                return false;
            }
            if owner == target {
                return true;
            }
            current = owner;
        }
        false
    }
}

pub(super) fn editable(window: usize) -> Result<bool, String> {
    let automation = automation()?;
    let focused = unsafe { automation.GetFocusedElement() }
        .map_err(|error| format!("The focused field could not be read: {error}"))?;
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window as *mut core::ffi::c_void, &mut process);
    }
    if process == 0 {
        return Ok(false);
    }
    let owner = unsafe { focused.CurrentProcessId() }.unwrap_or(0) as u32;
    if owner != process || flag(&focused, IUIAutomationElement::CurrentIsPassword) {
        return Ok(false);
    }
    let kind = unsafe { focused.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
    if kind == UIA_EditControlTypeId
        || kind == UIA_DocumentControlTypeId
        || kind == UIA_ComboBoxControlTypeId
    {
        return Ok(true);
    }
    if let Ok(value) =
        unsafe { focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
    {
        if unsafe { value.CurrentIsReadOnly() }
            .map(|flag| !flag.as_bool())
            .unwrap_or(false)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn automation() -> Result<IUIAutomation, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("The screen could not be read: {error}"))
    }
}

fn root(automation: &IUIAutomation, window: usize) -> Result<IUIAutomationElement, String> {
    unsafe { automation.ElementFromHandle(HWND(window as *mut core::ffi::c_void)) }
        .map_err(|error| format!("The window could not be read: {error}"))
}

fn walker(automation: &IUIAutomation) -> Result<IUIAutomationTreeWalker, String> {
    unsafe { automation.ControlViewWalker() }
        .map_err(|error| format!("The window could not be walked: {error}"))
}

pub(super) fn password_rects(window: usize) -> Vec<Rect> {
    let Ok(automation) = automation() else {
        return Vec::new();
    };
    let Ok(root) = root(&automation, window) else {
        return Vec::new();
    };
    let Ok(walker) = walker(&automation) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut nodes = 0usize;
    gather_passwords(&walker, &root, 0, &mut nodes, &mut out);
    out
}

fn gather_passwords(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    depth: usize,
    nodes: &mut usize,
    out: &mut Vec<Rect>,
) {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES {
        return;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES {
            return;
        }
        if flag(&element, IUIAutomationElement::CurrentIsPassword) {
            if let Ok(bounds) = unsafe { element.CurrentBoundingRectangle() } {
                let width = bounds.right - bounds.left;
                let height = bounds.bottom - bounds.top;
                if width > 0 && height > 0 {
                    out.push(Rect {
                        x: bounds.left,
                        y: bounds.top,
                        width,
                        height,
                    });
                }
            }
        } else {
            gather_passwords(walker, &element, depth + 1, nodes, out);
        }
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
}

pub(super) fn obstacles(window: usize) -> Result<Vec<Rect>, String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let size = unsafe { root.CurrentBoundingRectangle() }
        .ok()
        .and_then(|bounds| {
            let width = i64::from(bounds.right - bounds.left);
            let height = i64::from(bounds.bottom - bounds.top);
            (width > 0 && height > 0).then_some((width, height))
        });
    let mut rects = Vec::new();
    let mut nodes = 0;
    collect_obstacles(&walker, &root, 0, &mut nodes, &mut rects, size);
    Ok(rects)
}

const MAX_OBSTACLES: usize = 90;

fn collect_obstacles(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    depth: usize,
    nodes: &mut usize,
    out: &mut Vec<Rect>,
    root_size: Option<(i64, i64)>,
) {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= MAX_OBSTACLES {
        return;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES || out.len() >= MAX_OBSTACLES {
            return;
        }
        if !flag(&element, IUIAutomationElement::CurrentIsOffscreen)
            && !flag(&element, IUIAutomationElement::CurrentIsPassword)
        {
            if let Ok(bounds) = unsafe { element.CurrentBoundingRectangle() } {
                let width = bounds.right - bounds.left;
                let height = bounds.bottom - bounds.top;
                let area = i64::from(width) * i64::from(height);
                let huge = root_size
                    .is_some_and(|(root_w, root_h)| area >= root_w * root_h * 2 / 3 && area > 0);
                if width >= 8 && height >= 8 && !huge {
                    out.push(Rect {
                        x: bounds.left,
                        y: bounds.top,
                        width,
                        height,
                    });
                }
            }
        }
        collect_obstacles(walker, &element, depth + 1, nodes, out, root_size);
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
}

pub(super) fn read(window: usize) -> Result<Screen, String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let mut controls = Vec::new();
    let mut nodes = 0;
    let mut text = None;
    let mut scrollable = None;
    collect(
        &walker,
        &root,
        0,
        &mut nodes,
        &mut controls,
        &mut text,
        &mut scrollable,
    );
    Ok(Screen {
        title: clip(&name(&root), MAX_NAME),
        controls,
        scroll: position(scrollable),
        text: text.unwrap_or_default(),
    })
}

pub(super) fn click(window: usize, control: &Control) -> Result<String, String> {
    if !front(window) {
        return Err(NOT_FRONT.to_string());
    }
    let control_label = control.name.clone();
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let element = find_control(&walker, &root, control)?;
    if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
        if let Some((x, y)) = clickable_center(&element) {
            if crate::insert::click_point(window, x, y, false, 1).is_ok() {
                return Ok(format!("Clicked \"{control_label}\"."));
            }
        }
    } else if let Ok(scroll) = unsafe {
        element.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
    } {
        if unsafe { scroll.ScrollIntoView() }.is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(180));
            if !front(window) {
                return Err(NOT_FRONT.to_string());
            }
            if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
                if let Some((x, y)) = clickable_center(&element) {
                    if crate::insert::click_point(window, x, y, false, 1).is_ok() {
                        return Ok(format!("Clicked \"{control_label}\"."));
                    }
                }
            }
        }
    }
    if !front(window) {
        return Err(NOT_FRONT.to_string());
    }
    if press(&element).is_ok() {
        return Ok(format!("Pressed \"{control_label}\"."));
    }
    Err(format!(
        "\"{control_label}\" could not be clicked in front or through the accessibility tree."
    ))
}

fn clickable_center(element: &IUIAutomationElement) -> Option<(i32, i32)> {
    let area = unsafe { element.CurrentBoundingRectangle() }.ok()?;
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    (width > 0 && height > 0).then_some((area.left + width / 2, area.top + height / 2))
}

pub(super) fn scroll(window: usize, way: Way, large: bool) -> Result<(), String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let target = scrollable(&automation, &walker, &root)?;
    let pattern =
        unsafe { target.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }
            .map_err(|_| "Nothing in this window scrolls.".to_string())?;
    let step = if large {
        ScrollAmount_LargeIncrement
    } else {
        ScrollAmount_SmallIncrement
    };
    let (horizontal, vertical) = match way {
        Way::Up | Way::Down => (ScrollAmount_NoAmount, step),
        Way::Left | Way::Right => (step, ScrollAmount_NoAmount),
    };
    unsafe { pattern.Scroll(horizontal, vertical) }
        .map_err(|error| format!("The window did not scroll: {error}"))
}

pub(super) fn rect(window: usize, control: &Control) -> Result<Rect, String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let element = find_control(&walker, &root, control)?;
    let bounds = unsafe { element.CurrentBoundingRectangle() }
        .map_err(|error| format!("The control has no place on screen: {error}"))?;
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    if width <= 0 || height <= 0 {
        return Err("The control has no place on screen.".to_string());
    }
    Ok(Rect {
        x: bounds.left,
        y: bounds.top,
        width,
        height,
    })
}

pub(super) fn on_monitor(x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    !monitor.0.is_null()
}

pub(super) fn bounds(window: usize) -> Result<Rect, String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut rect = RECT::default();
    unsafe { GetWindowRect(HWND(window as *mut core::ffi::c_void), &mut rect) }
        .map_err(|error| format!("The window size could not be read: {error}"))?;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err("The window has no place on screen.".to_string());
    }
    Ok(Rect {
        x: rect.left,
        y: rect.top,
        width,
        height,
    })
}

pub(super) fn click_at(
    window: usize,
    x: i32,
    y: i32,
    right: bool,
    count: u8,
) -> Result<String, String> {
    crate::insert::click_point(window, x, y, right, count)?;
    let verb = match (right, count) {
        (true, 2) => "Right-clicked twice",
        (true, _) => "Right-clicked",
        (false, 2) => "Double-clicked",
        (false, _) => "Clicked",
    };
    Ok(format!("{verb} at ({x}, {y})."))
}

pub(super) fn drag(window: usize, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String, String> {
    crate::insert::drag_pointer(window, x1, y1, x2, y2)?;
    Ok(format!("Dragged from ({x1}, {y1}) to ({x2}, {y2})."))
}

fn scrollable(
    automation: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    root: &IUIAutomationElement,
) -> Result<IUIAutomationElement, String> {
    if let Ok(focused) = unsafe { automation.GetFocusedElement() } {
        if scrolls(&focused) {
            return Ok(focused);
        }
    }
    let mut nodes = 0;
    find_scrollable(walker, root, 0, &mut nodes)
        .ok_or_else(|| "Nothing in this window scrolls.".to_string())
}

fn find_scrollable(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    depth: usize,
    nodes: &mut usize,
) -> Option<IUIAutomationElement> {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES {
        return None;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES {
            return None;
        }
        if scrolls(&element) {
            return Some(element);
        }
        if let Some(found) = find_scrollable(walker, &element, depth + 1, nodes) {
            return Some(found);
        }
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
    None
}

fn position(target: Option<IUIAutomationElement>) -> Option<Scroll> {
    let target = target?;
    let pattern =
        unsafe { target.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }
            .ok()?;
    let horizontal = unsafe { pattern.CurrentHorizontalScrollPercent() }.unwrap_or(-1.0);
    let vertical = unsafe { pattern.CurrentVerticalScrollPercent() }.unwrap_or(-1.0);
    if horizontal < 0.0 && vertical < 0.0 {
        return None;
    }
    Some(Scroll {
        horizontal: horizontal.max(0.0),
        vertical: vertical.max(0.0),
    })
}

fn scrolls(element: &IUIAutomationElement) -> bool {
    let Ok(pattern) =
        (unsafe { element.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) })
    else {
        return false;
    };
    let vertical = unsafe { pattern.CurrentVerticallyScrollable() }
        .map(|flag| flag.as_bool())
        .unwrap_or(false);
    let horizontal = unsafe { pattern.CurrentHorizontallyScrollable() }
        .map(|flag| flag.as_bool())
        .unwrap_or(false);
    vertical || horizontal
}

fn collect(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    depth: usize,
    nodes: &mut usize,
    out: &mut Vec<Control>,
    text: &mut Option<String>,
    scrollable: &mut Option<IUIAutomationElement>,
) {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= MAX_CONTROLS {
        return;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES || out.len() >= MAX_CONTROLS {
            return;
        }
        if let Ok(kind) = unsafe { element.CurrentControlType() } {
            if !kind_name(kind).is_empty() {
                if let Some(control) = control(&element, kind) {
                    out.push(control);
                }
            }
            if text.is_none()
                && kind == UIA_DocumentControlTypeId
                && !flag(&element, IUIAutomationElement::CurrentIsPassword)
            {
                *text = text_of(&element);
            }
            if scrollable.is_none()
                && (kind == UIA_PaneControlTypeId
                    || kind == UIA_DocumentControlTypeId
                    || kind == UIA_ListControlTypeId
                    || kind == UIA_TableControlTypeId)
                && scrolls(&element)
            {
                *scrollable = Some(element.clone());
            }
        }
        collect(walker, &element, depth + 1, nodes, out, text, scrollable);
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
}

fn text_of(element: &IUIAutomationElement) -> Option<String> {
    let raw = unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
        .ok()
        .and_then(|pattern| unsafe { pattern.DocumentRange() }.ok())
        .and_then(|range| unsafe { range.GetText(MAX_TEXT as i32) }.ok())
        .map(|text| text.to_string())
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            let text = value(element);
            (!text.trim().is_empty()).then_some(text)
        })?;
    let tidy = raw.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = tidy
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let text = lines.join("\n");
    if text.is_empty() {
        None
    } else {
        Some(clip(&text, MAX_TEXT))
    }
}

fn find_control(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    control: &Control,
) -> Result<IUIAutomationElement, String> {
    let mut best: Option<(i32, IUIAutomationElement)> = None;
    let mut nodes = 0;
    search_control(walker, parent, control, 0, &mut nodes, &mut best);
    best.map(|(_, element)| element)
        .ok_or_else(|| format!("No control named \"{}\" is available.", control.name))
}

fn search_control(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    control: &Control,
    depth: usize,
    nodes: &mut usize,
    best: &mut Option<(i32, IUIAutomationElement)>,
) {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES {
        return;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES {
            return;
        }
        if fold(&name(&element)) == fold(&control.name)
            && !flag(&element, IUIAutomationElement::CurrentIsPassword)
            && flag(&element, IUIAutomationElement::CurrentIsEnabled)
        {
            let kind = unsafe { element.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
            let mut score = 0;
            if !control.kind.trim().is_empty()
                && kind_name(kind).eq_ignore_ascii_case(control.kind.trim())
            {
                score += 8;
            }
            if !control.value.is_empty() && value(&element) == control.value {
                score += 4;
            }
            if !flag(&element, IUIAutomationElement::CurrentIsOffscreen) {
                score += 2;
            }
            if best.as_ref().is_none_or(|(known, _)| score > *known) {
                *best = Some((score, element.clone()));
            }
        }
        search_control(walker, &element, control, depth + 1, nodes, best);
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
}

fn press(element: &IUIAutomationElement) -> Result<(), String> {
    if let Ok(invoke) =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
    {
        if unsafe { invoke.Invoke() }.is_ok() {
            return Ok(());
        }
    }
    if let Ok(select) = unsafe {
        element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    } {
        if unsafe { select.Select() }.is_ok() {
            return Ok(());
        }
    }
    if let Ok(expand) = unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
    } {
        if unsafe { expand.Expand() }.is_ok() {
            return Ok(());
        }
    }
    if let Ok(toggle) =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
    {
        if unsafe { toggle.Toggle() }.is_ok() {
            return Ok(());
        }
    }
    if let Ok(legacy) = unsafe {
        element.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
            UIA_LegacyIAccessiblePatternId,
        )
    } {
        if unsafe { legacy.DoDefaultAction() }.is_ok() {
            return Ok(());
        }
    }
    Err("This control cannot be pressed from here.".to_string())
}

pub(super) fn focus_control(window: usize, control: &Control) -> Result<(), String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let element = find_control(&walker, &root, control)?;
    unsafe { element.SetFocus() }
        .map_err(|error| format!("The field could not take focus: {error}"))
}

pub(super) fn click_pattern(window: usize, control: &Control) -> Result<String, String> {
    let automation = automation()?;
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let element = find_control(&walker, &root, control)?;
    if flag(&element, IUIAutomationElement::CurrentIsPassword)
        || !flag(&element, IUIAutomationElement::CurrentIsEnabled)
        || flag(&element, IUIAutomationElement::CurrentIsOffscreen)
    {
        return Err("This control cannot be used in the background.".to_string());
    }
    if let Ok(bounds) = unsafe { element.CurrentBoundingRectangle() } {
        let area = super::Rect {
            x: bounds.left,
            y: bounds.top,
            width: bounds.right.saturating_sub(bounds.left),
            height: bounds.bottom.saturating_sub(bounds.top),
        };
        if let Some(title) = covering_window(window, area) {
            return Err(format!("This control is covered by \"{title}\"."));
        }
    }
    if press(&element).is_ok() {
        return Ok(format!("Pressed \"{}\" in the background.", control.name));
    }
    Err("This control cannot be pressed in the background.".to_string())
}

fn field_candidates(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    depth: usize,
    nodes: &mut usize,
    out: &mut Vec<(IUIAutomationElement, String, String)>,
) {
    if depth > MAX_DEPTH || *nodes >= MAX_NODES || out.len() >= 8 {
        return;
    }
    let mut child = unsafe { walker.GetFirstChildElement(parent) };
    while let Ok(element) = child {
        *nodes += 1;
        if *nodes >= MAX_NODES || out.len() >= 8 {
            return;
        }
        if !flag(&element, IUIAutomationElement::CurrentIsPassword)
            && flag(&element, IUIAutomationElement::CurrentIsEnabled)
            && !flag(&element, IUIAutomationElement::CurrentIsOffscreen)
        {
            let kind = unsafe { element.CurrentControlType() }.unwrap_or(UIA_CONTROLTYPE_ID(0));
            if kind == UIA_EditControlTypeId
                || kind == UIA_DocumentControlTypeId
                || kind == UIA_ComboBoxControlTypeId
            {
                if let Ok(value) = unsafe {
                    element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                } {
                    let read_only = unsafe { value.CurrentIsReadOnly() }
                        .map(|flag| flag.as_bool())
                        .unwrap_or(true);
                    if !read_only {
                        let current = unsafe { value.CurrentValue() }
                            .map(|text| text.to_string())
                            .unwrap_or_default();
                        out.push((element.clone(), name(&element), current));
                    }
                }
            }
        }
        field_candidates(walker, &element, depth + 1, nodes, out);
        child = unsafe { walker.GetNextSiblingElement(&element) };
    }
}

pub(super) fn type_pattern(window: usize, text: &str) -> Result<String, String> {
    let automation = automation()?;
    if front(window) {
        let focused = unsafe { automation.GetFocusedElement() }
            .map_err(|_| "The focused field could not be read.".to_string())?;
        if flag(&focused, IUIAutomationElement::CurrentIsPassword) {
            return Err("The field in front is a password field.".to_string());
        }
        if let Ok(pattern) =
            unsafe { focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        {
            let read_only = unsafe { pattern.CurrentIsReadOnly() }
                .map(|flag| flag.as_bool())
                .unwrap_or(true);
            let current = unsafe { pattern.CurrentValue() }
                .map(|value| value.to_string())
                .unwrap_or_default();
            if !read_only && current.trim().is_empty() {
                unsafe { pattern.SetValue(&windows::core::BSTR::from(text)) }
                    .map_err(|error| format!("The field could not be filled: {error}"))?;
                return Ok(typed(Some(text)));
            }
        }
        return Err("The focused field needs the normal typing path.".to_string());
    }
    let root = root(&automation, window)?;
    let walker = walker(&automation)?;
    let mut fields = Vec::new();
    let mut nodes = 0;
    field_candidates(&walker, &root, 0, &mut nodes, &mut fields);
    let mut empty: Vec<(IUIAutomationElement, String)> = fields
        .into_iter()
        .filter(|(_, _, current)| current.trim().is_empty())
        .map(|(element, label, _)| (element, label))
        .collect();
    if empty.is_empty() {
        return Err("No empty field is available in the background.".to_string());
    }
    let target = if empty.len() == 1 {
        empty.remove(0)
    } else if front(window) {
        let focused = unsafe { automation.GetFocusedElement() }.ok();
        empty
            .into_iter()
            .find(|(element, _)| {
                focused.as_ref().is_some_and(|focused| {
                    unsafe { focused.GetRuntimeId() }
                        .ok()
                        .zip(unsafe { element.GetRuntimeId() }.ok())
                        .is_some_and(|(left, right)| left == right)
                })
            })
            .ok_or_else(|| {
                "More than one empty field is open; click the one to fill.".to_string()
            })?
    } else {
        return Err("More than one empty field is open; click the one to fill.".to_string());
    };
    let (element, label) = target;
    let pattern =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .map_err(|_| "The field cannot be filled in the background.".to_string())?;
    unsafe { pattern.SetValue(&windows::core::BSTR::from(text)) }
        .map_err(|error| format!("The field could not be filled: {error}"))?;
    let shown = if label.trim().is_empty() {
        "the empty field".to_string()
    } else {
        format!("\"{}\"", clip(&clean(&label), 60))
    };
    Ok(format!("Typed into {shown} in the background."))
}

fn control(element: &IUIAutomationElement, kind_id: UIA_CONTROLTYPE_ID) -> Option<Control> {
    let kind = kind_name(kind_id);
    if kind.is_empty() {
        return None;
    }
    let password = flag(element, IUIAutomationElement::CurrentIsPassword);
    let name = clip(&clean(&name(element)), MAX_NAME);
    let raw = if password {
        String::new()
    } else {
        clean(&value(element))
    };
    let value = clip(&mask_value(password, &raw), MAX_VALUE);
    if name.is_empty() && value.is_empty() {
        return None;
    }
    Some(Control {
        name,
        kind: kind.to_string(),
        enabled: flag(element, IUIAutomationElement::CurrentIsEnabled),
        offscreen: flag(element, IUIAutomationElement::CurrentIsOffscreen),
        focused: flag(element, IUIAutomationElement::CurrentHasKeyboardFocus),
        password,
        value,
    })
}

fn flag(
    element: &IUIAutomationElement,
    read: unsafe fn(&IUIAutomationElement) -> windows::core::Result<windows::core::BOOL>,
) -> bool {
    unsafe { read(element) }
        .map(|value| value.as_bool())
        .unwrap_or(false)
}

pub(super) fn focused_value(window: usize) -> Option<String> {
    let automation = automation().ok()?;
    let focused = unsafe { automation.GetFocusedElement() }.ok()?;
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(window as *mut core::ffi::c_void, &mut process);
    }
    if process == 0 {
        return None;
    }
    let owner = unsafe { focused.CurrentProcessId() }.unwrap_or(0) as u32;
    if owner != process {
        return None;
    }
    if flag(&focused, IUIAutomationElement::CurrentIsPassword) {
        return Some(super::PASSWORD_MASK.to_string());
    }
    let value =
        unsafe { focused.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .ok()?;
    let text = unsafe { value.CurrentValue() }.ok()?.to_string();
    Some(text)
}

fn name(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentName() }
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn value(element: &IUIAutomationElement) -> String {
    unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        .ok()
        .and_then(|pattern| unsafe { pattern.CurrentValue() }.ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

fn kind_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
    if id == UIA_ButtonControlTypeId {
        "button"
    } else if id == UIA_HyperlinkControlTypeId {
        "link"
    } else if id == UIA_EditControlTypeId {
        "field"
    } else if id == UIA_ComboBoxControlTypeId {
        "combo box"
    } else if id == UIA_CheckBoxControlTypeId {
        "check box"
    } else if id == UIA_RadioButtonControlTypeId {
        "radio button"
    } else if id == UIA_ListItemControlTypeId {
        "list item"
    } else if id == UIA_MenuItemControlTypeId {
        "menu item"
    } else if id == UIA_TabItemControlTypeId {
        "tab"
    } else if id == UIA_TreeItemControlTypeId {
        "tree item"
    } else if id == UIA_TextControlTypeId {
        "text"
    } else if id == UIA_DocumentControlTypeId {
        "document"
    } else {
        ""
    }
}
