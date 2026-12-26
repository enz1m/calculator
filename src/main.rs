#![forbid(unsafe_code)]
mod about;
mod app;
#[cfg(feature = "center")]
mod center;
mod engine;
mod i18n;
mod number;
mod shortcuts;
mod storage;
mod units;
mod view;

const APP_ID: &str = "dev.enzim.Calculator";

fn main() -> iced::Result {
    #[cfg(feature = "center")]
    let mut background = false;
    #[cfg(feature = "center")]
    for flag in std::env::args().skip(1) {
        if flag == "--export-agent-manifest" {
            use std::io::Write;
            let bytes =
                enzui_agent::center::installed::manifest(&center::registry(), center::metadata())
                    .expect("valid Calculator tool catalog");
            std::io::stdout().write_all(&bytes).expect("write catalog");
            return Ok(());
        }
        if flag == "--agent-background" {
            background = true;
        }
    }
    use enzui_widgets::app_shell::{DesktopApplicationIdentity, ShellLayout};
    use enzui_widgets::single_instance::{InstanceStart, SingleInstance};
    let mut instance = match SingleInstance::start(APP_ID) {
        InstanceStart::Forwarded => return Ok(()),
        InstanceStart::Owner(instance, _) => Some(instance),
    };
    #[cfg(feature = "center")]
    let presented = if background {
        match center::run_background(instance.take().expect("owned instance")) {
            Ok(Some(app)) => Some(app),
            Ok(None) => return Ok(()),
            Err(error) => {
                eprintln!("enzim-calculator: background mode: {error}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    #[cfg(feature = "center")]
    let boot = std::sync::Mutex::new(Some((instance, presented)));
    #[cfg(not(feature = "center"))]
    let instance = std::sync::Mutex::new(instance);
    let identity = DesktopApplicationIdentity::new(APP_ID).expect("valid desktop identity");
    let window = identity.apply_to_window_settings(iced::window::Settings {
        size: iced::Size::new(420.0, 620.0),
        // a phone's app area is shorter than that with the keyboard up
        min_size: (!enzui_widgets::phone::is_phone()).then(|| iced::Size::new(360.0, 540.0)),
        exit_on_close_request: false,
        ..identity.window_settings(ShellLayout::TitlebarContent)
    });
    enzui_widgets::app_setup::run_with_services(
        iced::application(
            move || {
                #[cfg(feature = "center")]
                {
                    let (inst, pres) = boot
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take()
                        .unwrap_or((None, None));
                    if let Some(app) = pres {
                        return (app, iced::Task::none());
                    }
                    let (mut app, task) = app::Calculator::new();
                    app.desktop = inst.unwrap_or_else(SingleInstance::standalone);
                    (app, task)
                }
                #[cfg(not(feature = "center"))]
                {
                    let (mut app, task) = app::Calculator::new();
                    app.desktop = instance
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take()
                        .unwrap_or_else(SingleInstance::standalone);
                    (app, task)
                }
            },
            app::Calculator::update,
            view::root,
        )
        .title(|_: &app::Calculator| i18n::tr("Calculator"))
        .theme(app::Calculator::theme)
        .subscription(app::Calculator::subscription)
        .window(window),
        enzui_widgets::app_setup::AppServices::default().localizer(i18n::from_environment()),
    )
}
