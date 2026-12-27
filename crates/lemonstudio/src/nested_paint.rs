// Copyright (C) 2026 ONIRIQUE
// SPDX-License-Identifier: GPL-3.0-or-later
// This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

//! A plugin may open a message box while it starts (a licence it asks for), from inside one of winit's callbacks. winit
//! cannot draw then and asks for another WM_PAINT each time it gets one, without end; and Windows only shows a message
//! box once its thread has no message left. The box never appeared and the project never finished opening. Here a
//! paint winit could not deliver is dropped, and asked for again once the callback is over (`take_missed`).

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_NOINTERNALPAINT, RDW_VALIDATE};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::WM_PAINT;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

thread_local! {
    /// Frames winit asked us to draw (`drew`), and whether one was dropped.
    static DRAWN: Cell<u32> = const { Cell::new(0) };
    static MISSED: Cell<bool> = const { Cell::new(false) };
}

/// Watches the paints of `window`, one of winit's.
pub fn watch(window: &winit::window::Window) {
    if let Ok(RawWindowHandle::Win32(w)) = window.window_handle().map(|h| h.as_raw()) {
        // SAFETY: our own live window, on its own thread; Windows drops the subclass with the window.
        unsafe { SetWindowSubclass(w.hwnd.get() as HWND, Some(proc), 1, 0) };
    }
}

/// winit delivered a `RedrawRequested`.
pub fn drew() {
    DRAWN.set(DRAWN.get().wrapping_add(1));
}

/// Whether a frame was dropped since the last call.
pub fn take_missed() -> bool {
    MISSED.replace(false)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    let before = DRAWN.get();
    // SAFETY: called by Windows for the window this was set on.
    unsafe {
        let r = DefSubclassProc(h, msg, w, l);
        if msg == WM_PAINT && DRAWN.get() == before {
            RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_VALIDATE | RDW_NOINTERNALPAINT);
            MISSED.set(true);
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible, MessageBoxW, PostMessageW, WM_CLOSE};
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows};
    use winit::window::{Window, WindowId};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Draws, opens a message box from inside a callback as a plugin does, then draws again.
    #[derive(Default)]
    struct Shell {
        window: Option<Window>,
        asked: bool,
        drawn_after: bool,
    }

    impl ApplicationHandler for Shell {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            let at = winit::dpi::PhysicalPosition::new(-1200, 300);
            let w = el.create_window(Window::default_attributes().with_position(at).with_active(false).with_skip_taskbar(true)).unwrap();
            watch(&w);
            w.request_redraw();
            self.window = Some(w);
        }

        fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if event != WindowEvent::RedrawRequested {
                return;
            }
            drew();
            if self.asked {
                self.drawn_after = true;
                el.exit();
            }
        }

        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            let w = self.window.as_ref().unwrap();
            if !std::mem::replace(&mut self.asked, true) {
                w.request_redraw();
                // SAFETY: a plain message box, closed by the test's other thread.
                unsafe { MessageBoxW(std::ptr::null_mut(), wide("licence").as_ptr(), wide("nested paint test").as_ptr(), 0) };
            }
            if take_missed() {
                w.request_redraw();
            }
        }
    }

    /// Opens real windows: `cargo test -p lemonstudio nested_paint -- --ignored`.
    #[test]
    #[ignore]
    fn a_message_box_opened_by_a_starting_plugin_shows() {
        let seen = std::thread::spawn(|| {
            let (end, mut seen) = (Instant::now() + Duration::from_secs(5), false);
            while Instant::now() < end && !seen {
                std::thread::sleep(Duration::from_millis(50));
                // SAFETY: plain queries and a posted message.
                unsafe {
                    let h = FindWindowW(std::ptr::null(), wide("nested paint test").as_ptr());
                    seen = !h.is_null() && IsWindowVisible(h) != 0;
                    if seen {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                    }
                }
            }
            if !seen {
                eprintln!("the message box never showed");
                std::process::exit(1);
            }
        });
        let mut shell = Shell::default();
        EventLoop::builder().with_any_thread(true).build().unwrap().run_app(&mut shell).unwrap();
        seen.join().unwrap();
        assert!(shell.drawn_after, "the frame dropped under the box is drawn afterwards");
    }
}
