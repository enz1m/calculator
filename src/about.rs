use enzui_widgets::about_dialog::AppAbout;

pub(crate) const INFO: AppAbout = AppAbout {
    name: "Calculator",
    icon: include_bytes!("../assets/calculator.svg"),
    description: "Calculate expressions and convert units.",
    version: env!("CARGO_PKG_VERSION"),
    license: env!("CARGO_PKG_LICENSE"),
    repository: env!("CARGO_PKG_REPOSITORY"),
};
