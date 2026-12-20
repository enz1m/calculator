//! Calculator's enzui-center functions, behind the `center` feature.

use enzui_agent::center::background::{
    BackgroundApp, BackgroundExit, DEFAULT_IDLE_EXIT, Disposition, run as run_background_loop,
};
use enzui_agent::center::task_host::{TaskHost, TaskHostError};
use enzui_agent::center::{
    AppFunction, AppFunctionRegistry, AppMetadata, CenterFailure, CenterHost, CenterOutcome,
    CenterProvision, CenterStatus, CenterTurn, ConnectorEvent, ConsentScope, FunctionRisk,
    FunctionSpec, object_schema,
};
use iced::{Subscription, Task};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use crate::app::{Calculator, Message};
use crate::engine::evaluate;
use crate::number::Number;

pub(crate) const CENTER_APP_ID: &str = crate::APP_ID;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CenterCall {
    Calculate { expression: String, degrees: bool },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CalcArgs {
    expression: String,
    #[serde(default = "default_degrees")]
    degrees: bool,
}

fn default_degrees() -> bool {
    true
}

pub(crate) fn registry() -> AppFunctionRegistry<CenterCall> {
    let scopes = vec![
        ConsentScope::Once,
        ConsentScope::Session,
        ConsentScope::Always,
    ];
    let calculate = FunctionSpec::new(
        "calculate",
        "Calculate an expression",
        "Evaluates a mathematical expression (arithmetic, powers, roots, percentages, trig) and returns the exact or formatted result.",
        object_schema(
            json!({
                "expression": {"type": "string", "minLength": 1, "maxLength": 512},
                "degrees": {"type": "boolean"}
            }),
            &["expression"],
        ),
        object_schema(
            json!({
                "expression": {"type": "string"},
                "result": {"type": "string"}
            }),
            &["expression", "result"],
        ),
        FunctionRisk::ReadOnly,
        scopes,
    );
    AppFunctionRegistry::from_functions(vec![
        AppFunction::typed(calculate, |args: CalcArgs| CenterCall::Calculate {
            expression: args.expression,
            degrees: args.degrees,
        })
        .expect("calculate spec"),
    ])
    .expect("the calculator registry is valid")
}

pub(crate) fn metadata() -> AppMetadata {
    AppMetadata {
        id: CENTER_APP_ID.into(),
        name: "Calculator".into(),
        description: "Scientific calculator".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

pub(crate) fn evaluate_call(expression: &str, degrees: bool) -> CenterOutcome {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return Err(CenterFailure::new(
            "invalid_arguments",
            "expression cannot be empty",
        ));
    }
    match evaluate(trimmed, degrees, &Number::default(), '.') {
        Ok(value) => Ok(json!({
            "expression": trimmed,
            "result": value.format(),
        })),
        Err(err) => Err(CenterFailure::new("invalid_arguments", err.to_string())),
    }
}

impl Calculator {
    pub(crate) fn start_center(&mut self) {
        if self.center.is_some() {
            return;
        }
        let Some(provision) = CenterProvision::discover(CENTER_APP_ID) else {
            return;
        };
        match CenterHost::spawn(provision, metadata(), registry()) {
            Ok(host) => self.center = Some(host),
            Err(error) => eprintln!("enzim-calculator: center connector disabled: {error}"),
        }
    }

    pub(crate) fn center_subscription(&self) -> Subscription<Message> {
        self.center
            .as_ref()
            .map_or_else(Subscription::none, |host| {
                host.subscription(Message::Center)
            })
    }

    pub(crate) fn center_event(&mut self, event: ConnectorEvent) -> Task<Message> {
        let Some(host) = self.center.as_mut() else {
            return Task::none();
        };
        let CenterTurn::Call(call, request) = host.receive_with_ends(event).turn else {
            return Task::none();
        };
        let outcome = match request {
            CenterCall::Calculate {
                expression,
                degrees,
            } => evaluate_call(&expression, degrees),
        };
        if let Some(host) = self.center.as_mut() {
            host.answer(call, outcome);
        }
        Task::none()
    }
}

#[derive(Clone, Debug)]
enum BgMsg {
    App(Message),
    TaskRefused,
    #[cfg(test)]
    TestCall(String),
}

struct Background {
    app: Calculator,
    present: bool,
    tasks: Arc<TaskHost<BgMsg>>,
    #[cfg(test)]
    allow_idle_without_host: bool,
    #[cfg(test)]
    test_result: Option<Result<serde_json::Value, CenterFailure>>,
}

impl BackgroundApp for Background {
    type Message = BgMsg;

    fn update(&mut self, message: BgMsg) -> Task<BgMsg> {
        match message {
            BgMsg::App(msg) => {
                if matches!(msg, Message::Launched) {
                    if !self.app.desktop.drain::<()>(None).0.is_empty() {
                        self.present = true;
                    }
                    return Task::none();
                }
                self.app.update(msg).map(BgMsg::App)
            }
            BgMsg::TaskRefused => Task::none(),
            #[cfg(test)]
            BgMsg::TestCall(expr) => {
                self.test_result = Some(evaluate_call(&expr, true));
                Task::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<BgMsg> {
        Subscription::batch([
            self.app.center_subscription().map(BgMsg::App),
            self.app
                .desktop
                .subscription(|_| Message::Launched)
                .map(BgMsg::App),
            self.tasks
                .subscription(1, |res| res.unwrap_or(BgMsg::TaskRefused)),
        ])
    }

    fn disposition(&self) -> Disposition {
        if self.present {
            return Disposition::Present;
        }
        let live_calls = self.app.center.as_ref().map_or(0, CenterHost::live_calls);
        if live_calls > 0 || self.tasks.has_work() {
            return Disposition::Working;
        }
        let Some(host) = self.app.center.as_ref() else {
            #[cfg(test)]
            if self.allow_idle_without_host {
                return Disposition::Idle;
            }
            return Disposition::Exit;
        };
        match host.status() {
            CenterStatus::Stopped(_) | CenterStatus::Disconnected(_) => Disposition::Exit,
            _ => Disposition::Idle,
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        let deadline = self.app.center.as_ref()?.next_deadline()?;
        let wait = deadline
            .duration_since(SystemTime::now())
            .unwrap_or_default();
        Some(Instant::now() + wait)
    }

    fn wake(&mut self) -> Task<BgMsg> {
        if let Some(host) = self.app.center.as_mut() {
            let _ = host.poll_ended();
        }
        Task::none()
    }

    fn refused(&mut self, _error: TaskHostError) -> Task<BgMsg> {
        Task::none()
    }
}

pub(crate) fn run_background(
    instance: enzui_widgets::single_instance::SingleInstance,
) -> Result<Option<Calculator>, String> {
    let tasks =
        Arc::new(TaskHost::spawn().map_err(|error| format!("task host did not start: {error}"))?);
    let (mut app, boot) = Calculator::new();
    app.desktop = instance;
    match run_background_loop(
        Background {
            app,
            present: false,
            tasks: Arc::clone(&tasks),
            #[cfg(test)]
            allow_idle_without_host: false,
            #[cfg(test)]
            test_result: None,
        },
        boot.map(BgMsg::App),
        &tasks,
        DEFAULT_IDLE_EXIT,
    )
    .map_err(|error| error.to_string())?
    {
        BackgroundExit::Present(bg) => Ok(Some(bg.app)),
        BackgroundExit::Idle(mut bg) | BackgroundExit::Exit(mut bg) => {
            if let Some(host) = bg.app.center.take() {
                host.shutdown();
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn calculate_evaluates_expressions_and_has_flat_schema() {
        let reg = registry();
        let spec = reg.descriptor("calculate").expect("calculate registered");
        assert_eq!(spec.risk, FunctionRisk::ReadOnly);
        assert!(spec.input_schema.get("oneOf").is_none());

        let ok = evaluate_call("(12 + 8) * 3 / 4", true).expect("evaluated");
        assert_eq!(ok["result"], "15");

        assert!(evaluate_call("1 / 0", true).is_err());
        assert!(evaluate_call("   ", true).is_err());
    }

    #[test]
    fn background_worker_delivers_tasks_serves_call_and_exits_on_idle() {
        let tasks = Arc::new(TaskHost::spawn().expect("task host"));
        let (app, boot) = Calculator::new();
        let call_task = Task::perform(async { "(12 + 8) * 3".to_owned() }, BgMsg::TestCall);
        let exit = run_background_loop(
            Background {
                app,
                present: false,
                tasks: Arc::clone(&tasks),
                allow_idle_without_host: true,
                test_result: None,
            },
            Task::batch([boot.map(BgMsg::App), call_task]),
            &tasks,
            Duration::from_millis(80),
        )
        .expect("background loop");
        let BackgroundExit::Idle(bg) = exit else {
            panic!("expected BackgroundExit::Idle");
        };
        let res = bg
            .test_result
            .expect("call delivered via task subscription")
            .expect("calculation succeeded");
        assert_eq!(res["result"], "60");
        assert!(!tasks.has_work());
    }
}
