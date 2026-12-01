// Off-screen layout host for DOMLineBreaksComputer. All COM objects live on the measuring STA.
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::WindowsAndMessaging::*,
    },
};

fn error(e: windows::core::Error) -> String {
    e.to_string()
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn wait<T>(rx: mpsc::Receiver<Result<T, String>>, shutdown: &AtomicBool) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if shutdown.load(Ordering::Acquire) {
            return Err("The text measurement host is closing".into());
        }
        match rx.try_recv() {
            Ok(v) => return v,
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err("WebView2 closed the layout request".into())
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err("Timed out waiting for WebView2 layout".into());
        }
        unsafe {
            MsgWaitForMultipleObjectsEx(None, 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut msg = MSG::default();
            for _ in 0..128 {
                if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
pub(super) struct Browser {
    shutdown: Arc<AtomicBool>,
    view: ICoreWebView2,
    controller: ICoreWebView2Controller,
    _host: Window,
    _apartment: Apartment,
}
impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
impl Browser {
    pub fn new(profile: &Path, shutdown: Arc<AtomicBool>) -> Result<Self, String> {
        let profile = std::path::absolute(profile).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&profile)
            .map_err(|e| format!("Cannot open the layout cache {}: {e}", profile.display()))?;
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(error)?;
            let apartment = Apartment;
            let host = Window(
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("STATIC"),
                    w!("rsCode text measurement"),
                    WS_POPUP,
                    0,
                    0,
                    1024,
                    768,
                    None,
                    None,
                    None,
                    None,
                )
                .map_err(error)?,
            );
            let options: ICoreWebView2EnvironmentOptions =
                CoreWebView2EnvironmentOptions::default().into();
            options
                .SetAdditionalBrowserArguments(&HSTRING::from(
                    "--disable-background-networking --disable-component-update --disable-sync",
                ))
                .map_err(error)?;
            let (tx, rx) = mpsc::channel();
            let cb =
                CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                    let _ = tx.send(hr.map_err(error).and_then(|_| {
                        env.ok_or_else(|| "WebView2 environment is unavailable".into())
                    }));
                    Ok(())
                }));
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(profile.as_os_str()),
                &options,
                &cb,
            )
            .map_err(error)?;
            let env = wait(rx, &shutdown)?;
            let (tx, rx) = mpsc::channel();
            let cb =
                CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, c| {
                    let _ = tx.send(hr.map_err(error).and_then(|_| {
                        c.ok_or_else(|| "Missing WebView2 layout controller".into())
                    }));
                    Ok(())
                }));
            env.CreateCoreWebView2Controller(host.0, &cb)
                .map_err(error)?;
            let controller = wait(rx, &shutdown)?;
            controller
                .SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 1024,
                    bottom: 768,
                })
                .map_err(error)?;
            controller.SetIsVisible(false).map_err(error)?;
            let view = controller.CoreWebView2().map_err(error)?;
            let settings = view.Settings().map_err(error)?;
            settings.SetIsWebMessageEnabled(false).map_err(error)?;
            settings.SetAreHostObjectsAllowed(false).map_err(error)?;
            settings.SetAreDevToolsEnabled(false).map_err(error)?;
            settings
                .SetAreDefaultScriptDialogsEnabled(false)
                .map_err(error)?;
            let (tx, rx) = mpsc::channel();
            let ready = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let mut ok = Default::default();
                if let Some(args) = args {
                    args.IsSuccess(&mut ok)?;
                }
                let _ = tx.send(if ok.as_bool() {
                    Ok(())
                } else {
                    Err("Unable to initialize the layout document".into())
                });
                Ok(())
            }));
            let mut token = Default::default();
            view.add_NavigationCompleted(&ready, &mut token)
                .map_err(error)?;
            view.NavigateToString(&HSTRING::from(r#"<!doctype html><meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'"><style>.mtkfullwidth{display:inline-block;box-sizing:border-box;text-align:center}</style><body><div id="lines"></div>"#)).map_err(error)?;
            let result = wait(rx, &shutdown);
            view.remove_NavigationCompleted(token).map_err(error)?;
            result?;
            Ok(Self {
                shutdown,
                view,
                controller,
                _host: host,
                _apartment: apartment,
            })
        }
    }
    pub fn eval(&self, script: &str) -> Result<String, String> {
        let (tx, rx) = mpsc::channel();
        let cb = ExecuteScriptCompletedHandler::create(Box::new(move |hr, result| {
            let _ = tx.send(hr.map_err(error).map(|_| result));
            Ok(())
        }));
        unsafe {
            self.view
                .ExecuteScript(&HSTRING::from(script), &cb)
                .map_err(error)?;
        }
        wait(rx, &self.shutdown)
    }
}
