use laravel::{
    inertia::{self, Page, props},
    prelude::Params,
};

use crate::sources;

pub async fn dashboard() -> Page {
    inertia::render("Dashboard", props! { demo => !sources::live() })
}

pub async fn alerts() -> Page {
    inertia::render("Alerts", props! {})
}

pub async fn analytics() -> Page {
    inertia::render("Analytics", props! {})
}

pub async fn contract(Params(id): Params<i32>) -> Page {
    inertia::render("Contract", props! { id => id.to_string() })
}
