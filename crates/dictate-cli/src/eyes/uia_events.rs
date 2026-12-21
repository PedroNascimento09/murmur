// SPDX-License-Identifier: AGPL-3.0-only
#![allow(clippy::inline_always, clippy::ref_as_ptr)]
use windows::core::{implement, Ref, Result};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement,
    IUIAutomationEventHandler, IUIAutomationEventHandler_Impl,
    IUIAutomationStructureChangedEventHandler, IUIAutomationStructureChangedEventHandler_Impl,
    StructureChangeType, TreeScope_Children, TreeScope_Subtree, UIA_LiveRegionChangedEventId,
    UIA_NotificationEventId, UIA_Window_WindowClosedEventId, UIA_Window_WindowOpenedEventId,
    UIA_EVENT_ID,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

use super::{broadcast, foreground_window, set_error, Signal, UiaEvent, UiaKind};

#[implement(IUIAutomationEventHandler)]
struct Handler;

impl IUIAutomationEventHandler_Impl for Handler_Impl {
    fn HandleAutomationEvent(
        &self,
        sender: Ref<'_, IUIAutomationElement>,
        eventid: UIA_EVENT_ID,
    ) -> Result<()> {
        let Some(element) = sender.as_ref() else {
            return Ok(());
        };
        let kind = if eventid == UIA_Window_WindowOpenedEventId {
            UiaKind::WindowOpened
        } else if eventid == UIA_Window_WindowClosedEventId {
            UiaKind::WindowClosed
        } else if eventid == UIA_LiveRegionChangedEventId {
            UiaKind::LiveRegion
        } else if eventid == UIA_NotificationEventId {
            UiaKind::Notification
        } else {
            return Ok(());
        };
        forward(kind, element);
        Ok(())
    }
}

#[implement(IUIAutomationStructureChangedEventHandler)]
struct Structure;

impl IUIAutomationStructureChangedEventHandler_Impl for Structure_Impl {
    fn HandleStructureChangedEvent(
        &self,
        sender: Ref<'_, IUIAutomationElement>,
        _change: StructureChangeType,
        _runtime_id: *const SAFEARRAY,
    ) -> Result<()> {
        if let Some(element) = sender.as_ref() {
            forward(UiaKind::StructureChanged, element);
        }
        Ok(())
    }
}

fn forward(kind: UiaKind, element: &IUIAutomationElement) {
    let mut window = unsafe { element.CurrentNativeWindowHandle() }
        .map(|handle| handle.0 as usize)
        .unwrap_or(0);
    let front = foreground_window();
    if window == 0 {
        window = front;
    }
    if window == 0 {
        return;
    }
    if matches!(
        kind,
        UiaKind::StructureChanged | UiaKind::LiveRegion | UiaKind::Notification
    ) && window != front
    {
        return;
    }
    let name = unsafe { element.CurrentName() }
        .map(|text| text.to_string())
        .unwrap_or_default();
    let name: String = name.trim().chars().take(200).collect();
    if name.is_empty() {
        return;
    }
    broadcast(Signal::Uia(UiaEvent {
        kind,
        window,
        name,
        detail: String::new(),
    }));
}

pub(super) fn start() {
    let _ = std::thread::Builder::new()
        .name("murmur-eyes-uia".to_string())
        .spawn(run);
}

fn run() {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }
    let automation: IUIAutomation =
        match unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
            Ok(value) => value,
            Err(error) => {
                set_error(format!("the window events did not start: {error}"));
                return;
            }
        };
    let root = match unsafe { automation.GetRootElement() } {
        Ok(root) => root,
        Err(error) => {
            set_error(format!("the window events did not start: {error}"));
            return;
        }
    };
    let handler: IUIAutomationEventHandler = Handler.into();
    for event in [
        UIA_Window_WindowOpenedEventId,
        UIA_Window_WindowClosedEventId,
        UIA_LiveRegionChangedEventId,
        UIA_NotificationEventId,
    ] {
        if let Err(error) = unsafe {
            automation.AddAutomationEventHandler(
                event,
                &root,
                TreeScope_Subtree,
                None::<&IUIAutomationCacheRequest>,
                &handler,
            )
        } {
            set_error(format!("a window event could not be watched: {error}"));
        }
    }
    let structure: IUIAutomationStructureChangedEventHandler = Structure.into();
    if let Err(error) = unsafe {
        automation.AddStructureChangedEventHandler(
            &root,
            TreeScope_Children,
            None::<&IUIAutomationCacheRequest>,
            &structure,
        )
    } {
        set_error(format!("window changes could not be watched: {error}"));
    }
    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
